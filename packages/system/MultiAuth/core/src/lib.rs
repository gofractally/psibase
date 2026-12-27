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
//!
//! AND HOW WHOEVER ASKS STANDS TO AN ACCOUNT ([`Standing`]): the word the
//! query service answers and the client plugin reads, and the sentences of
//! the query service's refusals. One definition for both ends.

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
/// `Removed`: the account.
pub const MAX_REMOVED_DATA: usize = 8;
const _: () = assert!(MAX_RECORD_CHANGED_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_PROPOSAL_MADE_DATA <= MAX_EVENT_DATA);
/// WHAT THE LARGEST OF EACH REALLY PACKS TO. More than the declared
/// arithmetic above says (which counts a record in a list as the sum of
/// its members): a record in a list is packed with more than that. Both
/// are within the node's limit; a test packs the largest of each and
/// holds it to these.
pub const MAX_RECORD_CHANGED_PACKED: usize = 1552;
pub const MAX_PROPOSAL_MADE_PACKED: usize = 852;
pub const MAX_REMOVED_PACKED: usize = 9;
/// The most members that are accounts an [`ui::AuthMultiUi::Invited`]
/// names: a stored record has at most 32 (`auth-multi`'s `MAX_MEMBERS`),
/// and only an account with a stored record makes invites.
pub const MAX_INVITE_MEMBERS: usize = 32;
/// `Invited`: the account, the person and who invited (8 each), the level
/// and the two numbers (1 each), the list's offset (4) and each member
/// (8 + 1).
pub const MAX_INVITED_DATA: usize = 8 * 3 + 3 + 4 + MAX_INVITE_MEMBERS * 9;
/// `InviteClosed`: the account and the person (8 each), how (1).
pub const MAX_INVITE_CLOSED_DATA: usize = 17;
pub const MAX_INVITED_PACKED: usize = 415;
pub const MAX_INVITE_CLOSED_PACKED: usize = 18;
const _: () = assert!(MAX_INVITED_DATA <= MAX_EVENT_DATA);
const _: () = assert!(MAX_INVITED_PACKED <= MAX_EVENT_DATA);

/// How an invite ended (`InviteClosed::how`).
pub const INVITE_ACCEPTED: u8 = 1;
pub const INVITE_DECLINED: u8 = 2;
pub const INVITE_WITHDRAWN: u8 = 3;

/// THE NUMBERS IN FORCE while people who were invited have not
/// all accepted. An account is made with the approvals it is ASKED to
/// need (`wanted_needed` for a send, `wanted_control` for a change of
/// control); what it needs NOW is never more than the members that have
/// accepted and may approve (`approvers`):
///
/// ```text
/// needed  = min(wanted_needed, approvers), at least 1
/// control = min(wanted_control, approvers), at least `needed`
/// ```
///
/// Worked out again each time somebody accepts. One who was invited
/// counts for nothing until then.
pub fn numbers_in_force(wanted_needed: u8, wanted_control: u8, approvers: usize) -> (u8, u8) {
    let most = approvers.clamp(1, u8::MAX as usize) as u8;
    let needed = wanted_needed.clamp(1, most);
    let control = wanted_control.clamp(needed, most);
    (needed, control)
}

/// The numbers an account may be ASKED to need when it is made by one
/// person who invites `invited_approvers` others at the
/// approve level: from 1 to all of them, the maker included, and for a
/// change of control no fewer than for a send.
pub fn may_be_wanted(wanted_needed: u8, wanted_control: u8, invited_approvers: usize) -> bool {
    let most = 1 + invited_approvers;
    wanted_needed >= 1 && wanted_needed <= wanted_control && wanted_control as usize <= most
}

/// NO ACCOUNT BECOMES A MEMBER BY BEING NAMED. When an account's record
/// is set, every account the new list names must be a member already
/// (`members`: the accounts of the stored record, who are there because
/// they made the account or accepted an invite). The first that is not,
/// in the order named; none if the list adds nobody. Leaving members
/// out, and naming one again at another level, adds nobody. Keys are not
/// asked about: a key is no person.
pub fn named_but_no_member(
    members: &[psibase::AccountNumber],
    named: &[psibase::AccountNumber],
) -> Option<psibase::AccountNumber> {
    named.iter().copied().find(|name| !members.contains(name))
}

/// What the caller is told then.
pub fn not_a_member_text(name: psibase::AccountNumber) -> String {
    format!("{} is not a member: invite them", name)
}

/// What a read of an account is refused with where NOBODY IS SIGNED IN (the
/// query came with no session, or was passed on from another app's page).
pub const NO_SESSION: &str = "not authorized: sign in to be answered about an account";
/// What it is refused with where the service holds NO RECORD of the account.
pub const NO_RECORD: &str = "auth-multi has no record of the account";
/// What it is refused with where whoever asks is NOT ONE OF THE ACCOUNT'S
/// PEOPLE (and is not the account).
pub const NOT_MEMBER: &str = "not authorized: only a member of the account";

/// HOW WHOEVER ASKS STANDS TO AN ACCOUNT: the query service's answer to
/// `standing(account)`, as one word ([`Standing::word`]).
///
/// THREE STATES ARE REFUSED A RECORD, AND THEY ARE THREE: nobody is signed
/// in, there is no record, whoever asks is not one of its people. They were
/// one sentence, and a reader that went by the sentence took a session that
/// was not sent for "this is not shown to you". Each has its own sentence
/// now ([`NO_SESSION`], [`NO_RECORD`], [`NOT_MEMBER`]), and A READER DOES
/// NOT GO BY THE SENTENCES AT ALL: it asks `standing` and is answered a
/// value. A run that failed gives no such answer, whatever its words say.
///
/// WHOEVER IS NOT SIGNED IN IS TOLD THAT AND NOTHING ELSE: [`Standing::of`]
/// looks at the session first, so no standing and no refusal tells somebody
/// without one which accounts have a record here. (A record that is public
/// is answered to anybody, without its people: [`Standing::record`].)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nobody is signed in.
    NoSession,
    /// The service holds no record of the account.
    NoRecord,
    /// There is a record, it is not public, and whoever asks is not one of
    /// its people.
    NotMember,
    /// The record is public and whoever asks is not one of its people: it
    /// is shown without them.
    Public,
    /// Whoever asks is one of its people (any level), or the account.
    Member,
}

impl Standing {
    pub const ALL: [Standing; 5] = [
        Standing::NoSession,
        Standing::NoRecord,
        Standing::NotMember,
        Standing::Public,
        Standing::Member,
    ];

    /// `signed_in`: the query came with somebody's session. `record`: none
    /// where the service holds no record of the account; else (whether the
    /// record is public, whether whoever asks is one of its people or the
    /// account itself).
    pub fn of(signed_in: bool, record: Option<(bool, bool)>) -> Standing {
        match (signed_in, record) {
            (false, _) => Standing::NoSession,
            (true, None) => Standing::NoRecord,
            (true, Some((_, true))) => Standing::Member,
            (true, Some((true, false))) => Standing::Public,
            (true, Some((false, false))) => Standing::NotMember,
        }
    }

    /// The word `standing(account)` answers.
    pub fn word(self) -> &'static str {
        match self {
            Standing::NoSession => "no-session",
            Standing::NoRecord => "no-record",
            Standing::NotMember => "not-member",
            Standing::Public => "public",
            Standing::Member => "member",
        }
    }

    /// The standing a word says; none: it is none of the five.
    pub fn of_word(word: &str) -> Option<Standing> {
        Standing::ALL
            .into_iter()
            .find(|standing| standing.word() == word)
    }

    /// WHAT IS FOR THE ACCOUNT'S PEOPLE ALONE (its proposals, its history,
    /// its members): answered to whoever stands as [`Standing::Member`],
    /// and refused everybody else in the sentence of their own state.
    pub fn people_only(self) -> Result<(), &'static str> {
        match self {
            Standing::Member => Ok(()),
            Standing::NoSession => Err(NO_SESSION),
            Standing::NoRecord => Err(NO_RECORD),
            Standing::NotMember | Standing::Public => Err(NOT_MEMBER),
        }
    }

    /// WHAT `record(account)` DOES for whoever stands so, where the record
    /// is `public` or not (no record is not public). `Ok(true)`: answered
    /// in full. `Ok(false)`: answered WITHOUT its people, which a public
    /// record is to anybody, signed in or not. `Err`: refused, in the
    /// sentence of the state.
    pub fn record(self, public: bool) -> Result<bool, &'static str> {
        match (self.people_only(), public) {
            (Ok(()), _) => Ok(true),
            (Err(_), true) => Ok(false),
            (Err(why), false) => Err(why),
        }
    }
}

/// WHO IS TOLD OF AN INVITE, and that it ended: the person it is to, the
/// members (who have accepted) and the account, each once. Nobody else
/// who was invited.
pub fn told_of_an_invite(
    account: psibase::AccountNumber,
    person: psibase::AccountNumber,
    members: &[psibase::AccountNumber],
) -> Vec<psibase::AccountNumber> {
    let mut told = vec![person];
    for other in members.iter().chain([&account]) {
        if !told.contains(other) {
            told.push(*other);
        }
    }
    told
}
const _: () = assert!(MAX_RECORD_CHANGED_PACKED <= MAX_EVENT_DATA);
const _: () = assert!(MAX_PROPOSAL_MADE_PACKED <= MAX_EVENT_DATA);

/// THE SERVICE'S UI EVENTS that carry what changed.
/// WHO IS TOLD OF A RECORD CHANGE, and what: the members after it and the
/// account are told the record (`RecordChanged`); a member before it that
/// is none after it is told that it was removed (`Removed`), and nothing
/// of the record. Each once. (`before`, `after`: the members that are
/// accounts.)
pub fn told_of_a_record_change(
    account: psibase::AccountNumber,
    before: &[psibase::AccountNumber],
    after: &[psibase::AccountNumber],
) -> (Vec<psibase::AccountNumber>, Vec<psibase::AccountNumber>) {
    let mut record: Vec<psibase::AccountNumber> = Vec::new();
    for member in after.iter().chain([&account]) {
        if !record.contains(member) {
            record.push(*member);
        }
    }
    let mut removed: Vec<psibase::AccountNumber> = Vec::new();
    for member in before {
        if !record.contains(member) && !removed.contains(member) {
            removed.push(*member);
        }
    }
    (record, removed)
}

pub mod ui {
    use crate::{MAX_ACTIONS, MAX_INVITE_MEMBERS, MAX_MEMBERS, MAX_REASON_BYTES};
    use psibase::{AccountNumber, MethodNumber};
    use psio::pssz::{BoundedList, BoundedString};

    /// A member that is an account, and its level (1 view, 2 propose,
    /// 3 approve).
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
    pub struct MemberLevel {
        pub account: AccountNumber,
        pub level: u8,
    }

    /// One action of a proposal: whose it is and which.
    #[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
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
        /// members as they are now and to the account
        /// (`told_of_a_record_change`).
        ///
        /// A reader replaces what it holds of the account with this, and
        /// takes out of the account's open proposals the approvals and
        /// rejections of whoever is no longer at level 3 (the service
        /// did the same).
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
        /// THE READER IS NO MEMBER OF `account` ANY MORE. Sent, when a
        /// record changes, to each member before the change that is none
        /// after it, and to nobody else. A reader holds nothing of the
        /// account any more.
        #[bit(9)]
        Removed { account: AccountNumber },
        /// `person` IS INVITED TO `account` at `level`, by
        /// `by`, and is no member until it accepts. With it: the members
        /// that have accepted, each once with its level; the approvals a
        /// send needs now (`needed`) and those it was asked to need once
        /// enough have accepted (`wanted`; the same where nothing more
        /// was asked). Sent to the person, the members and the account
        /// when the invite is made, and to the person alone, again, when
        /// the account's record changes while the invite is open.
        ///
        /// The person holds it among the invites made to them (replacing
        /// one of the same account); a member holds, of it, who was
        /// invited at what level by whom.
        #[bit(10)]
        Invited {
            account: AccountNumber,
            person: AccountNumber,
            by: AccountNumber,
            level: u8,
            needed: u8,
            wanted: u8,
            members: BoundedList<MemberLevel, MAX_INVITE_MEMBERS>,
        },
        /// THE INVITE OF `account` TO `person` ENDED: accepted (1: the
        /// person is a member from now, and the record that says so
        /// follows), declined (2) or withdrawn (3). Sent to the person,
        /// the members before it and the account. A reader holds the
        /// invite no more.
        #[bit(11)]
        InviteClosed {
            account: AccountNumber,
            person: AccountNumber,
            how: u8,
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
            events
                .iter()
                .map(|e| (e.bit, e.name.as_str()))
                .collect::<Vec<_>>(),
            [
                (7, "RecordChanged"),
                (8, "ProposalMade"),
                (9, "Removed"),
                (10, "Invited"),
                (11, "InviteClosed")
            ]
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
                "Removed" => super::MAX_REMOVED_DATA,
                "Invited" => super::MAX_INVITED_DATA,
                "InviteClosed" => super::MAX_INVITE_CLOSED_DATA,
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
        let removed = AuthMultiUi::Removed {
            account: account("larimerllc"),
        };
        let data = removed.clone().into_data();
        assert_eq!(data.len(), super::MAX_REMOVED_PACKED);
        assert_eq!(AuthMultiUi::decode(1 << 9, &data), Some(removed));
        let invited = AuthMultiUi::Invited {
            account: account("larimerllc"),
            person: account("dave"),
            by: account("alice"),
            level: 3,
            needed: 255,
            wanted: 255,
            members: BoundedList(
                (0..super::MAX_INVITE_MEMBERS)
                    .map(|i| MemberLevel {
                        account: AccountNumber::new(1000 + i as u64),
                        level: 3,
                    })
                    .collect(),
            ),
        };
        let data = invited.clone().into_data();
        assert_eq!(data.len(), super::MAX_INVITED_PACKED);
        assert_eq!(AuthMultiUi::decode(1 << 10, &data), Some(invited));
        let closed = AuthMultiUi::InviteClosed {
            account: account("larimerllc"),
            person: account("dave"),
            how: super::INVITE_DECLINED,
        };
        let data = closed.clone().into_data();
        assert_eq!(data.len(), super::MAX_INVITE_CLOSED_PACKED);
        assert_eq!(AuthMultiUi::decode(1 << 11, &data), Some(closed));
    }

    /// What an account needs now is never more than the approvers that
    /// have accepted, never less than 1, and control never less than a
    /// send; with everybody in, it is what was asked.
    #[test]
    fn the_numbers_in_force_never_exceed_the_accepted_approvers() {
        use super::numbers_in_force as f;
        // 2 of 3 asked (3 for control), as people accept.
        assert_eq!(f(2, 3, 1), (1, 1));
        assert_eq!(f(2, 3, 2), (2, 2));
        assert_eq!(f(2, 3, 3), (2, 3));
        // More accepted than asked for changes nothing.
        assert_eq!(f(2, 3, 5), (2, 3));
        // Never 0, with nobody or with nothing asked; control at least a send.
        assert_eq!(f(0, 0, 0), (1, 1));
        assert_eq!(f(3, 1, 4), (3, 3));
    }

    /// An account is asked to need from 1 to everybody who could approve,
    /// its maker included; control no fewer than a send.
    #[test]
    fn what_may_be_asked_is_bounded_by_the_maker_and_the_invited_approvers() {
        use super::may_be_wanted as ok;
        assert!(ok(1, 1, 0));
        assert!(ok(2, 3, 2));
        assert!(!ok(0, 1, 2), "nothing needed");
        assert!(!ok(2, 1, 2), "control below a send");
        assert!(!ok(2, 4, 2), "more than could ever approve");
        assert!(!ok(2, 2, 0), "alone, and two asked");
    }

    /// A record names only who is a member already: the first who is not
    /// is said, by name; leaving out and naming again add nobody.
    #[test]
    fn a_record_adds_no_account_that_is_not_a_member_already() {
        let n = account;
        let members = [n("alice"), n("bob"), n("carol")];
        use super::named_but_no_member as who;
        // The same, fewer, in another order: nobody is added.
        assert_eq!(who(&members, &members), None);
        assert_eq!(who(&members, &[n("carol"), n("alice")]), None);
        assert_eq!(who(&members, &[]), None);
        // One who is no member, wherever it is named; the first of two.
        assert_eq!(who(&members, &[n("dave")]), Some(n("dave")));
        assert_eq!(
            who(&members, &[n("alice"), n("bob"), n("dave")]),
            Some(n("dave"))
        );
        assert_eq!(
            who(&members, &[n("erin"), n("alice"), n("dave")]),
            Some(n("erin"))
        );
        // A record that is not there yet has no members: anybody named is none.
        assert_eq!(who(&[], &[n("alice")]), Some(n("alice")));
        assert_eq!(
            super::not_a_member_text(n("dave")),
            "dave is not a member: invite them"
        );
    }

    /// The person, the accepted members and the account are told of an
    /// invite, each once.
    #[test]
    fn an_invite_is_told_to_the_person_the_members_and_the_account() {
        let n = account;
        assert_eq!(
            super::told_of_an_invite(
                n("larimerllc"),
                n("dave"),
                &[n("alice"), n("bob"), n("alice")]
            ),
            [n("dave"), n("alice"), n("bob"), n("larimerllc")]
        );
        assert_eq!(
            super::told_of_an_invite(n("larimerllc"), n("dave"), &[n("dave")]),
            [n("dave"), n("larimerllc")]
        );
    }

    /// A member removed by a change is told that, and is not among those
    /// told the record; whoever stays or joins, and the account, are told
    /// the record, each once.
    #[test]
    fn a_removed_member_is_told_it_was_removed_and_not_the_record() {
        let n = account;
        let (record, removed) = super::told_of_a_record_change(
            n("larimerllc"),
            &[n("alice"), n("bob"), n("carol")],
            &[n("bob"), n("dave"), n("bob")],
        );
        assert_eq!(record, [n("bob"), n("dave"), n("larimerllc")]);
        assert_eq!(removed, [n("alice"), n("carol")]);
        // Nobody removed: nobody is told so. The account among its own members is told once.
        let (record, removed) = super::told_of_a_record_change(
            n("larimerllc"),
            &[n("alice")],
            &[n("alice"), n("larimerllc")],
        );
        assert_eq!(record, [n("alice"), n("larimerllc")]);
        assert!(removed.is_empty());
        // The record's end (no members any more): each is told it was removed.
        let (record, removed) =
            super::told_of_a_record_change(n("larimerllc"), &[n("alice"), n("bob")], &[]);
        assert_eq!(record, [n("larimerllc")]);
        assert_eq!(removed, [n("alice"), n("bob")]);
    }

    /// THE FAULT: two of the states in which a record is refused answered
    /// as one (they were one sentence: nobody signed in, no record, and not
    /// one of its people), or the session looked at after the record, so
    /// that somebody who is not signed in is told which accounts have a
    /// record or are public. Every combination of a session and a record
    /// has one standing; each standing has its own word, which reads back.
    #[test]
    fn each_state_a_record_is_refused_in_is_a_standing_of_its_own() {
        use super::Standing::{self, *};
        // (public, one of its people)
        let records = [
            None,
            Some((false, false)),
            Some((true, false)),
            Some((false, true)),
            Some((true, true)),
        ];
        // Nobody signed in: that, whatever there is.
        assert_eq!(
            records.map(|record| Standing::of(false, record)),
            [NoSession; 5]
        );
        // Somebody signed in.
        assert_eq!(
            records.map(|record| Standing::of(true, record)),
            [NoRecord, NotMember, Public, Member, Member]
        );

        let words = Standing::ALL.map(Standing::word);
        assert_eq!(
            words,
            ["no-session", "no-record", "not-member", "public", "member"]
        );
        for standing in Standing::ALL {
            assert_eq!(Standing::of_word(standing.word()), Some(standing));
        }
        // A word that is none of the five is no standing: not by its case,
        // not by a part of it, not the words of a refusal.
        for word in [
            "",
            "Member",
            "members",
            "not shown",
            "none",
            "view",
            super::NOT_MEMBER,
        ] {
            assert_eq!(Standing::of_word(word), None, "{word:?}");
        }
    }

    /// THE FAULT: somebody who is not signed in, or an account that has no
    /// record, refused in the sentence for "not one of its people"; or a
    /// record answered to somebody it is not for. What is for the account's
    /// people is answered to them alone; the three refusals are three
    /// sentences, none of which holds another; and a public record is
    /// answered without its people to everybody else, signed in or not.
    #[test]
    fn each_refusal_is_the_sentence_of_its_own_state() {
        use super::Standing::*;
        use super::{NOT_MEMBER, NO_RECORD, NO_SESSION};
        assert_eq!(Member.people_only(), Ok(()));
        assert_eq!(NoSession.people_only(), Err(NO_SESSION));
        assert_eq!(NoRecord.people_only(), Err(NO_RECORD));
        assert_eq!(NotMember.people_only(), Err(NOT_MEMBER));
        // (Public is the record, not what is for its people.)
        assert_eq!(Public.people_only(), Err(NOT_MEMBER));

        let sentences = [NO_SESSION, NO_RECORD, NOT_MEMBER];
        for (at, one) in sentences.iter().enumerate() {
            for (other_at, other) in sentences.iter().enumerate() {
                assert!(at == other_at || !one.contains(other), "{one:?} {other:?}");
            }
        }
        // The sentence the service always had for "not one of its people".
        assert_eq!(NOT_MEMBER, "not authorized: only a member of the account");

        // `record`: in full to its people, public or not.
        assert_eq!(
            (Member.record(false), Member.record(true)),
            (Ok(true), Ok(true))
        );
        // A public record: without its people, to everybody else.
        assert_eq!(Public.record(true), Ok(false));
        assert_eq!(NoSession.record(true), Ok(false));
        // One that is not public: refused, each in its own sentence.
        assert_eq!(NoSession.record(false), Err(NO_SESSION));
        assert_eq!(NoRecord.record(false), Err(NO_RECORD));
        assert_eq!(NotMember.record(false), Err(NOT_MEMBER));
    }
}
