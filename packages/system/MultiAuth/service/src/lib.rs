//! `auth-multi`: the basic auth service of a shared account
//! (gofractally/psibase#2536).
//!
//! An account that selects this service is controlled by its RECORD: a
//! list of members, each a key or an account with a level, and the number
//! of approvals a send needs.
//!
//! - VIEW: may adopt the account and see what it sees. Nothing more.
//! - PROPOSE: also stores actions to be sent as the account (`propose`).
//! - APPROVE: also counts toward the approvals needed.
//!
//! The account acts in two ways, both this service's own:
//!
//! - by proposal. A Propose or Approve member stores actions with a
//!   reason (`propose`, the member's own transaction, which the member
//!   pays for); Approve members approve as themselves (`approve`, theirs
//!   too). THE SEND IS A SEPARATE TRANSACTION WITH NO SIGNATURE whose one
//!   action is `account -> auth-multi::sendPreApproved(id)`: it aborts
//!   unless that proposal has the approvals it needs, otherwise erases it
//!   and runs its actions as the account. The account is the first
//!   sender, so the account is billed. Anybody may push it. A send that
//!   aborts leaves the proposal and its approvals as they were; they
//!   expire with the proposal.
//! - directly: a transaction sent as the account, carrying claims (keys)
//!   that satisfy enough Approve members. A key member is satisfied by
//!   its own claim. An account member is satisfied by one claim its own
//!   auth service accepts for it. EACH CLAIM COUNTS FOR ONE MEMBER: a key
//!   two members share does not count twice.
//!
//! `checkAuthSys` says yes in exactly those two cases. A View or Propose
//! member gets no. A transaction with no sufficient claims is accepted
//! for the account only when it is exactly the one action
//! `sendPreApproved` of a proposal that is approved.
//! (Before a node runs a transaction it asks about the first action
//! alone, with no transaction to read: there the send is let in when the
//! account has any proposal that could be sent, and checked exactly when
//! it runs.)
//!
//! Approvals of a proposal are counted the same way: over distinct
//! Approve members that are accounts, and two approvals brought by
//! transactions that carried the same one key count once.
//!
//! CONTROL. Changing the record (`setRecord`, `setDefiner`), the
//! account's authorities (`accounts::setManager`, `accounts::setOwner`) or anything sent
//! through `transact::runAs` needs the record's control rule: `control`
//! approvals, at least as many as a send needs.
//!
//! A SET DEFINED BY ANOTHER SERVICE. An account may name a definer: then
//! no member list is stored, and each time the members are needed the
//! definer is asked (`ask_definer`). It answers from
//! whatever it keeps (the producers service: the producers in force).
//!
//! NESTING. A member that is an account may itself be under this service
//! or under `auth-delg`. The direct path then asks this service again:
//! it answers at most `MAX_DEPTH` deep, says no to an account that is
//! already being asked (a cycle), and asks at most `MAX_QUESTIONS`
//! questions for one top-level check. None of it rests on the chain's
//! limit of nested calls.
//!
//! Every change of who may act as an account is told to `roles`, the
//! registry, and emitted as an event to those it concerns.
#![allow(non_snake_case)]

pub mod events;

use psibase::{AccountNumber, Action, Claim, MethodNumber};

/// The most members a stored record may have.
pub const MAX_MEMBERS: usize = 32;
/// The most members a definer's answer is read to.
pub const MAX_DEFINED: usize = 128;
/// The most bytes of a member's label.
pub const MAX_LABEL_BYTES: usize = 64;
/// The most actions a proposal may hold.
pub const MAX_ACTIONS: usize = 16;
/// The most bytes of action arguments a proposal may hold, all together.
pub const MAX_ACTION_BYTES: usize = 64 * 1024;
/// The most bytes of a proposal's reason, and of a rejection's.
pub const MAX_REASON_BYTES: usize = 512;
/// A proposal lives at least this long, and at most that long (seconds).
pub const MIN_LIFETIME: u32 = 60;
pub const MAX_LIFETIME: u32 = 30 * 24 * 60 * 60;
/// How long a proposal lives when neither it nor the record says.
pub const DEFAULT_LIFETIME: u32 = 7 * 24 * 60 * 60;
/// The most open proposals one account may have.
pub const MAX_OPEN: usize = 32;
/// The most closed proposals kept for one account (see `Closed`).
pub const MAX_CLOSED: usize = 16;
/// The most proposals one `sweep` closes.
pub const MAX_SWEEP: u32 = 32;
/// How deep the direct path follows members that are accounts under this
/// service again.
pub const MAX_DEPTH: usize = 5;
/// The most questions (calls of a member's auth service) one top-level
/// check asks, at every depth together.
pub const MAX_QUESTIONS: u32 = 64;
/// The most claims of a transaction the direct path looks at, and the
/// most an approval remembers.
pub const MAX_CLAIMS: usize = 8;

/// The levels. `NONE` is the answer for somebody who is not a member.
pub const NONE: u8 = 0;
pub const VIEW: u8 = 1;
pub const PROPOSE: u8 = 2;
pub const APPROVE: u8 = 3;

/// How a proposal ended (`Closed::outcome`).
pub const EXECUTED: u8 = 1;
pub const REJECTED: u8 = 2;
pub const EXPIRED: u8 = 3;
pub const WITHDRAWN: u8 = 4;

/// What an account is doing about one exact action (`Work::state`).
pub const DECIDING: u8 = 1;
pub const SENT: u8 = 2;
pub const DECLINED: u8 = 3;

/// THE HASH OF AN ACTION an account sends, by which anybody (another
/// auth service's page, a plugin) asks whether the account is working on
/// sending it: the SHA-256 of
///
/// ```text
/// service   8 bytes, the account number, least significant byte first
/// method    8 bytes, the method number, least significant byte first
/// rawData   the packed arguments, as they are in the action
/// ```
///
/// The sender is not part of it: it is the account that is asked about.
pub fn action_hash(service: AccountNumber, method: MethodNumber, rawData: &[u8]) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(16 + rawData.len());
    bytes.extend_from_slice(&service.value.to_le_bytes());
    bytes.extend_from_slice(&method.value.to_le_bytes());
    bytes.extend_from_slice(rawData);
    psibase::sha256(&bytes)
}

/// The hashes of a proposal's actions, each once.
pub fn action_hashes(actions: &[Action]) -> Vec<[u8; 32]> {
    let mut list = Vec::new();
    for action in actions {
        let hash = action_hash(action.service, action.method, &action.rawData);
        if !list.contains(&hash) {
            list.push(hash);
        }
    }
    list
}

/// The word of a level, as the queries give it.
pub fn level_word(level: u8) -> &'static str {
    match level {
        VIEW => "view",
        PROPOSE => "propose",
        APPROVE => "approve",
        _ => "none",
    }
}

/// The word of an outcome, as the queries give it.
pub fn outcome_word(outcome: u8) -> &'static str {
    match outcome {
        EXECUTED => "executed",
        REJECTED => "rejected",
        EXPIRED => "expired",
        WITHDRAWN => "withdrawn",
        _ => "open",
    }
}

/// Whether an action sent as the account changes who controls it.
///
/// `service` and `method` may be the pattern of a consent (`allowedActions`
/// of runAs), where the null name stands for any: a pattern that COVERS a
/// change of control is one. The account's code speaks as the account, so
/// anything sent to setcode is one too.
pub fn is_control(service: AccountNumber, method: MethodNumber) -> bool {
    use psibase::services::{accounts, transact};
    let is = |name: &str| method == MethodNumber::from(name);
    let any = method.value == 0;
    service.value == 0
        || (service == SERVICE && (any || is("setRecord") || is("setDefiner")))
        || (service == accounts::SERVICE && (any || is("setManager") || is("setOwner")))
        || (service == transact::SERVICE && (any || is("runAs")))
        || service == psibase::account!("setcode")
}

/// A claim as one number, for telling claims apart. (Two different
/// claims with the same number would count as one: fewer approvals,
/// never more.)
pub fn claim_number(claim: &Claim) -> u64 {
    let mut bytes = claim.service.value.to_le_bytes().to_vec();
    bytes.extend_from_slice(&claim.rawData);
    let hash = psibase::sha256(&bytes);
    u64::from_le_bytes(hash[..8].try_into().unwrap())
}

pub use roles::RoleInfo;

/// The members of an account, however they are kept, and what it takes.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct MemberSet {
    pub members: Vec<tables::Member>,
    /// Approvals a send needs.
    pub needed: u8,
    /// Approvals a change of control needs.
    pub control: u8,
}

impl MemberSet {
    /// The level of `who` (an account) in this set.
    pub fn level_of(&self, who: AccountNumber) -> u8 {
        self.members
            .iter()
            .filter(|m| m.account == Some(who))
            .map(|m| m.level)
            .max()
            .unwrap_or(NONE)
    }

    /// The Approve members that are accounts, each once.
    pub fn approvers(&self) -> Vec<AccountNumber> {
        let mut list = Vec::new();
        for member in &self.members {
            if let (Some(account), APPROVE) = (member.account, member.level) {
                if !list.contains(&account) {
                    list.push(account);
                }
            }
        }
        list
    }

    /// The members that are accounts, each once with its level.
    pub fn accounts(&self) -> Vec<(AccountNumber, u8)> {
        let mut list: Vec<(AccountNumber, u8)> = Vec::new();
        for member in &self.members {
            if let Some(account) = member.account {
                if !list.iter().any(|(a, _)| *a == account) {
                    list.push((account, self.level_of(account)));
                }
            }
        }
        list
    }

    /// How many approvals `proposal` needs.
    pub fn needed_for(&self, proposal: &tables::Proposal) -> usize {
        if proposal.control {
            self.control as usize
        } else {
            self.needed as usize
        }
    }

    /// How many approvals `proposal` has that count now: of Approve
    /// members that are accounts, each once, and no two of them by the
    /// same one key.
    pub fn approvals_of(&self, proposal: &tables::Proposal) -> usize {
        let approvers = self.approvers();
        let mut seen: Vec<AccountNumber> = Vec::new();
        let mut free = 0;
        let mut keyed: Vec<&Vec<u64>> = Vec::new();
        for approval in &proposal.approvals {
            if !approvers.contains(&approval.member) || seen.contains(&approval.member) {
                continue;
            }
            seen.push(approval.member);
            if approval.keys.is_empty() {
                free += 1;
            } else {
                keyed.push(&approval.keys);
            }
        }
        let mut keys: Vec<u64> = Vec::new();
        for list in &keyed {
            for key in list.iter() {
                if !keys.contains(key) {
                    keys.push(*key);
                }
            }
        }
        free + matching(keyed.len(), keys.len(), usize::MAX, &mut |left, right| {
            keyed[left].contains(&keys[right])
        })
    }

    /// How many of `accounts` are Approve members: each member once.
    pub fn count_among(&self, accounts: &[AccountNumber]) -> usize {
        self.approvers()
            .iter()
            .filter(|m| accounts.contains(m))
            .count()
    }

    /// The members that are accounts and may still approve `proposal`.
    pub fn can_still_approve(&self, proposal: &tables::Proposal) -> Vec<AccountNumber> {
        self.approvers()
            .into_iter()
            .filter(|m| !proposal.approvals.iter().any(|a| a.member == *m))
            .collect()
    }
}

/// The size of the largest pairing of `left` things with `right` things
/// in which each is used once, where `pairs(l, r)` says whether the two
/// may be paired. Stops at `enough`. `pairs` is asked at most once for
/// each pair.
pub fn matching(
    left: usize,
    right: usize,
    enough: usize,
    pairs: &mut dyn FnMut(usize, usize) -> bool,
) -> usize {
    fn augment(
        l: usize,
        right: usize,
        known: &mut [Option<bool>],
        visited: &mut [bool],
        taken: &mut [Option<usize>],
        pairs: &mut dyn FnMut(usize, usize) -> bool,
    ) -> bool {
        for r in 0..right {
            if visited[r] {
                continue;
            }
            let at = l * right + r;
            let edge = match known[at] {
                Some(edge) => edge,
                None => {
                    let edge = pairs(l, r);
                    known[at] = Some(edge);
                    edge
                }
            };
            if !edge {
                continue;
            }
            visited[r] = true;
            let free = match taken[r] {
                None => true,
                Some(other) => augment(other, right, known, visited, taken, pairs),
            };
            if free {
                taken[r] = Some(l);
                return true;
            }
        }
        false
    }

    let mut known = vec![None; left * right];
    let mut taken = vec![None; right];
    let mut size = 0;
    for l in 0..left {
        if size >= enough {
            break;
        }
        let mut visited = vec![false; right];
        if augment(l, right, &mut known, &mut visited, &mut taken, pairs) {
            size += 1;
        }
    }
    size
}

/// THE DEFINER'S QUESTION. A definer is any service with the action
///
/// ```text
/// authSet(account: AccountNumber) -> MemberSet
/// ```
///
/// which answers the members of `account` and what it takes, as they are
/// in force now. An account's record names its definer (`setDefiner`).
/// It is asked by `auth-multi` (and its query service) every time the
/// members are needed; nothing of the answer is stored.
pub fn ask_definer(definer: AccountNumber, account: AccountNumber) -> MemberSet {
    #[derive(psio::PsszPack)]
    struct AuthSet {
        account: AccountNumber,
    }
    let answer = psibase::call_or_abort(
        psibase::get_service(),
        definer,
        MethodNumber::from("authSet"),
        &psio::to_pssz(&AuthSet { account }),
        0,
    );
    match psio::from_pssz::<MemberSet>(&answer) {
        Ok(set) => set,
        Err(_) => psibase::abort_message("the definer's answer is not a set of members"),
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    /// One member: a key or an account (exactly one of the two), with
    /// its level and a label.
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Member {
        pub account: Option<AccountNumber>,
        /// The claim a transaction carries for this key: the verifier
        /// service and the public key. A key is always Approve.
        pub key: Option<Claim>,
        /// 1 view, 2 propose, 3 approve.
        pub level: u8,
        pub label: String,
    }

    /// Who controls `account`.
    #[table(name = "RecordTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Record {
        #[primary_key]
        pub account: AccountNumber,
        /// Empty while a definer is named.
        pub members: Vec<Member>,
        /// Approvals a send needs, over the Approve members.
        pub needed: u8,
        /// Approvals a change of control needs.
        pub control: u8,
        /// Anyone may view this account (View only).
        pub public: bool,
        /// How long a proposal lives when it does not say (seconds).
        pub lifetime: u32,
        /// The service that defines the members instead of `members`.
        pub definer: Option<AccountNumber>,
        /// How many times this record was set, and when last (seconds).
        pub changes: u32,
        pub changed: u32,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Approval {
        pub member: AccountNumber,
        /// Block time, seconds.
        pub when: u32,
        /// The claims of the transaction that brought it, as numbers
        /// (`claim_number`): what keeps one key from counting twice.
        pub keys: Vec<u64>,
    }

    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Rejection {
        pub member: AccountNumber,
        pub when: u32,
        pub reason: String,
    }

    /// Actions to be sent as `account`, while they wait for approvals.
    /// Erased when sent, rejected, withdrawn or swept.
    #[table(name = "ProposalTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Proposal {
        #[primary_key]
        pub id: u64,
        pub account: AccountNumber,
        pub proposer: AccountNumber,
        pub reason: String,
        /// Sent as they are; each one's sender is `account`.
        pub actions: Vec<Action>,
        /// One of the actions changes who controls the account: it needs
        /// the control rule.
        pub control: bool,
        /// As recorded. What counts is decided when it is counted
        /// (`MemberSet::approvals_of`).
        pub approvals: Vec<Approval>,
        pub rejections: Vec<Rejection>,
        /// Block times, seconds. From `expires` it can no longer be
        /// approved or sent.
        pub proposed: u32,
        pub expires: u32,
    }
    impl Proposal {
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
        #[secondary_key(2)]
        fn by_expiry(&self) -> (u32, u64) {
            (self.expires, self.id)
        }
        #[secondary_key(3)]
        fn by_proposer(&self) -> (AccountNumber, u64) {
            (self.proposer, self.id)
        }
    }

    /// How a proposal ended: the last `MAX_CLOSED` of each account.
    ///
    /// A STAND-IN. Rows no action reads again belong in history that a
    /// node may prune, answered by a query (gofractally/psibase#2309);
    /// until this service's history is indexed that way, the page's
    /// "executed, rejected, expired" list is answered from these rows,
    /// and the oldest is erased when a new one is added.
    #[table(name = "ClosedTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Closed {
        pub account: AccountNumber,
        pub id: u64,
        /// 1 executed, 2 rejected, 3 expired, 4 withdrawn.
        pub outcome: u8,
        /// Who ended it: the last to reject, the proposer who withdrew;
        /// for a send and for an expiry, nobody (0).
        pub by: AccountNumber,
        /// Block time, seconds.
        pub when: u32,
        pub proposer: AccountNumber,
        pub reason: String,
        /// The reason of the rejection that ended it.
        pub closeReason: String,
        pub proposed: u32,
        pub control: bool,
        pub approvals: Vec<Approval>,
        pub rejections: Vec<Rejection>,
        /// Which methods it would have called.
        pub methods: Vec<psibase::services::transact::ServiceMethod>,
        /// The hashes of its actions (`action_hash`): its rows of `Work`.
        pub hashes: Vec<[u8; 32]>,
    }
    impl Closed {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
    }

    /// Which accounts `member` was told to the registry as a member of:
    /// the registry's rows of this service, kept here too, because a
    /// service reads no table but its own. Written when the registry is
    /// told (`publish`), and only then.
    #[table(name = "MemberOfTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct MemberOf {
        pub member: AccountNumber,
        pub account: AccountNumber,
    }
    impl MemberOf {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.member, self.account)
        }
    }

    /// What an account is doing about one exact action, by the action's
    /// hash (`action_hash`): a row for each proposal that holds it, open
    /// (deciding) or among the closed ones that are kept (sent,
    /// declined). Erased with the `Closed` row of its proposal.
    #[table(name = "WorkTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Work {
        pub account: AccountNumber,
        pub hash: [u8; 32],
        /// The proposal.
        pub id: u64,
        /// 1 deciding, 2 sent, 3 declined (rejected, withdrawn, expired).
        pub state: u8,
    }
    impl Work {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, [u8; 32], u64) {
            (self.account, self.hash, self.id)
        }
    }

    #[table(name = "NextIdTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NextId {
        pub next: u64,
    }
    impl NextId {
        #[primary_key]
        fn pk(&self) {}
    }
}

/// Reads that the service and its query service share. Each opens this
/// service's tables for reading.
pub mod read {
    use crate::tables::*;
    use crate::*;
    use psibase::services::accounts;
    use psibase::{ServiceWrapper, Table};

    pub fn record(account: AccountNumber) -> Option<Record> {
        RecordTable::with_service(SERVICE)
            .get_index_pk()
            .get(&account)
    }

    /// Whether `account` has selected this service.
    pub fn in_force(account: AccountNumber) -> bool {
        accounts::Wrapper::call().exists(account)
            && accounts::Wrapper::call().getAuthOf(account) == SERVICE
    }

    /// The record of an account this service controls now.
    pub fn controlling(account: AccountNumber) -> Option<Record> {
        record(account).filter(|_| in_force(account))
    }

    /// The members of `record`'s account: the stored ones, or the
    /// definer's answer, read to `MAX_DEFINED` members. A definer's
    /// answer is taken as it is; counts that cannot be met are never met.
    pub fn set_of(record: &Record) -> MemberSet {
        match record.definer {
            None => MemberSet {
                members: record.members.clone(),
                needed: record.needed,
                control: record.control,
            },
            Some(definer) => {
                let mut set = ask_definer(definer, record.account);
                set.members.truncate(MAX_DEFINED);
                set.needed = set.needed.max(1);
                set.control = set.control.max(set.needed);
                set
            }
        }
    }

    pub fn proposal(id: u64) -> Option<Proposal> {
        ProposalTable::with_service(SERVICE).get_index_pk().get(&id)
    }

    /// The open proposals of `account` (at most `MAX_OPEN` exist),
    /// expired or not.
    pub fn proposals_of(account: AccountNumber) -> Vec<Proposal> {
        ProposalTable::with_service(SERVICE)
            .get_index_by_account()
            .range((account, 0)..=(account, u64::MAX))
            .collect()
    }

    pub fn closed_of(account: AccountNumber) -> Vec<Closed> {
        ClosedTable::with_service(SERVICE)
            .get_index_pk()
            .range((account, 0)..=(account, u64::MAX))
            .collect()
    }

    /// The proposals of `account` that hold the action with this hash,
    /// open or kept: (proposal, state).
    pub fn work(account: AccountNumber, hash: [u8; 32]) -> Vec<Work> {
        WorkTable::with_service(SERVICE)
            .get_index_pk()
            .range((account, hash, 0)..=(account, hash, u64::MAX))
            .collect()
    }

    /// The accounts under this service that `person` was told to the
    /// registry as a member of, and that this service still controls.
    pub fn accounts_of(person: AccountNumber) -> Vec<AccountNumber> {
        MemberOfTable::with_service(SERVICE)
            .get_index_pk()
            .range((person, AccountNumber::MIN)..=(person, AccountNumber::MAX))
            .take(256)
            .map(|row| row.account)
            .filter(|account| in_force(*account))
            .collect()
    }

    /// How many proposals of `account` wait for `person`: not expired,
    /// still short of the approvals they need, not approved by it, and
    /// it is an Approve member.
    pub fn waiting_count(person: AccountNumber, account: AccountNumber, now: u32) -> u32 {
        waiting(person, account, now).len() as u32
    }

    pub fn waiting(person: AccountNumber, account: AccountNumber, now: u32) -> Vec<Proposal> {
        let Some(record) = controlling(account) else {
            return Vec::new();
        };
        let set = set_of(&record);
        if set.level_of(person) != APPROVE {
            return Vec::new();
        }
        proposals_of(account)
            .into_iter()
            .filter(|p| {
                now < p.expires
                    && !p.approvals.iter().any(|a| a.member == person)
                    && set.approvals_of(p) < set.needed_for(p)
            })
            .collect()
    }

    /// The proposals of `account` that have the approvals they need and
    /// only wait to be sent, as a member of any level is told them
    /// (anyone may push the send; who is no member is told nothing).
    pub fn ready(person: AccountNumber, account: AccountNumber, now: u32) -> Vec<Proposal> {
        let Some(record) = controlling(account) else {
            return Vec::new();
        };
        let set = set_of(&record);
        if set.level_of(person) == NONE && person != account {
            return Vec::new();
        }
        proposals_of(account)
            .into_iter()
            .filter(|p| now < p.expires && set.approvals_of(p) >= set.needed_for(p))
            .collect()
    }
}

// (`recursive`: a member may itself be controlled by this service, so
// checkAuthSys is entered while it runs; and a sent action may be one of
// this service's own, sent by the account. No action keeps a row in memory
// across a call it makes: a proposal is erased before its actions run.)
#[psibase::service(name = "auth-multi", recursive = true, tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::events::{self, Event};
    use crate::tables::*;
    use crate::*;
    use psibase::services::transact::auth_interface::{AuthWrapper, OWNER_FLAG, READ_ONLY_FLAG};
    use psibase::services::transact::ServiceMethod;
    use psibase::services::{accounts, transact};
    use psibase::*;

    const NOT_APPROVER: &str = "not authorized: only a member who may approve";
    const NOT_PROPOSER: &str = "not authorized: only a member who may propose";
    const ONLY_VIEW: &str = "you can view this account but not act for it";
    const NO_PROPOSAL: &str = "no such proposal";
    const EXPIRED_TEXT: &str = "proposal expired";
    const NOT_CONTROLLED: &str = "account is not controlled by auth-multi";
    const NEEDS_CONTROL: &str = "changing who controls the account needs its control rule";
    const DEFINED: &str = "only the definer of this account's members may change them";

    // What the direct path keeps while it asks: the accounts being asked
    // about (outermost first) and how many questions the outermost check
    // has asked. Every entry of this service by a nested call sees them
    // (one instance for a transaction); each check leaves them as it
    // found them, and an abort ends the transaction.
    static mut ASKING: Vec<u64> = Vec::new();
    static mut QUESTIONS: u32 = 0;
    // The account whose control proposal is being sent, while its actions
    // run (0: none).
    static mut CONTROL_PASS: u64 = 0;

    #[allow(static_mut_refs)]
    fn asking() -> &'static mut Vec<u64> {
        unsafe { &mut ASKING }
    }

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn now() -> u32 {
        transact::Wrapper::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks() as u32
    }

    fn controlling(account: AccountNumber) -> Record {
        match read::controlling(account) {
            Some(record) => record,
            None => abort_message(NOT_CONTROLLED),
        }
    }

    fn proposal(id: u64) -> Proposal {
        match read::proposal(id) {
            Some(proposal) => proposal,
            None => abort_message(NO_PROPOSAL),
        }
    }

    /// The claims of the transaction that runs, the first `MAX_CLAIMS`.
    fn transaction_claims() -> Vec<Claim> {
        if !transact::Wrapper::call().isTransaction() {
            return Vec::new();
        }
        let mut claims = transact::Wrapper::call().getTransaction().claims;
        claims.truncate(MAX_CLAIMS);
        claims
    }

    fn method_of(action: &Action) -> ServiceMethod {
        ServiceMethod {
            service: action.service,
            method: action.method,
        }
    }

    // ---- the direct path -------------------------------------------------

    /// Whether `claims` satisfy at least `needed` Approve members of
    /// `set`, each by a claim of its own. `account` is whose set it is.
    fn claims_meet(
        account: AccountNumber,
        set: &MemberSet,
        needed: usize,
        flags: u32,
        action: &ServiceMethod,
        claims: &[Claim],
    ) -> bool {
        let stack = asking();
        // A cycle, or too deep: no. (Not an abort: the members that can
        // be decided still decide.)
        if stack.contains(&account.value) || stack.len() >= MAX_DEPTH {
            return false;
        }
        if stack.is_empty() {
            unsafe { QUESTIONS = 0 }
        }
        let claims = &claims[..claims.len().min(MAX_CLAIMS)];
        let approvers: Vec<&Member> = set
            .members
            .iter()
            .filter(|member| member.level == APPROVE)
            .collect();
        if needed == 0 || claims.is_empty() || approvers.len() < needed {
            return false;
        }
        stack.push(account.value);
        let met = matching(
            approvers.len(),
            claims.len(),
            needed,
            &mut |member, claim| {
                let (member, claim) = (approvers[member], &claims[claim]);
                if let Some(key) = &member.key {
                    return key == claim;
                }
                let Some(member) = member.account else {
                    return false;
                };
                unsafe {
                    if QUESTIONS >= MAX_QUESTIONS {
                        return false;
                    }
                    QUESTIONS += 1;
                }
                if !accounts::Wrapper::call().exists(member) {
                    return false;
                }
                // THE QUESTION KEEPS ITS LEVEL (gofractally/psibase#2593):
                // the member is asked as the transaction service asks an
                // account. Asked as an owner: the member's owner, as an
                // owner (its manager, where it set no owner).
                if flags & OWNER_FLAG != 0 {
                    let auth = accounts::Wrapper::call().getOwnerOf(member);
                    return AuthWrapper::call_to(auth).checkAuthSys(
                        flags,
                        member,
                        action.clone(),
                        vec![claim.clone()],
                    );
                }
                // Asked as a manager: the member's manager; only after its
                // no, the member's owner, if it set one, as an owner.
                let auth = accounts::Wrapper::call().getAuthOf(member);
                if AuthWrapper::call_to(auth).checkAuthSys(
                    flags,
                    member,
                    action.clone(),
                    vec![claim.clone()],
                ) {
                    return true;
                }
                match accounts::Wrapper::call().getOwnerRow(member) {
                    Some(owner) => AuthWrapper::call_to(owner).checkAuthSys(
                        flags | OWNER_FLAG,
                        member,
                        action.clone(),
                        vec![claim.clone()],
                    ),
                    None => false,
                }
            },
        );
        asking().pop();
        met >= needed
    }

    /// Whether the transaction that runs is exactly the send of an
    /// approved proposal of `account`: one action,
    /// `account -> auth-multi::sendPreApproved(id)`.
    fn is_pre_approved_send(account: AccountNumber, record: &Record, flags: u32) -> bool {
        if !transact::Wrapper::call().isTransaction() {
            // THE NODE'S CHECK BEFORE IT RUNS A TRANSACTION
            // (`transact::checkFirstAuth`): no transaction runs yet, so
            // which proposal is meant cannot be read. It is let in when
            // the account has a proposal that could be sent now; what is
            // let in is checked exactly, here again, when it runs.
            if flags & READ_ONLY_FLAG == 0 {
                return false;
            }
            let (set, now) = (read::set_of(record), now());
            return read::proposals_of(account).iter().any(|proposal| {
                now < proposal.expires && set.approvals_of(proposal) >= set.needed_for(proposal)
            });
        }
        let transaction = transact::Wrapper::call().getTransaction();
        let [action] = &transaction.actions[..] else {
            return false;
        };
        if action.sender != account
            || action.service != SERVICE
            || action.method != MethodNumber::from("sendPreApproved")
        {
            return false;
        }
        let Ok(args) = psio::from_pssz::<crate::action_structs::sendPreApproved>(&action.rawData)
        else {
            return false;
        };
        let Some(proposal) = read::proposal(args.id) else {
            return false;
        };
        if proposal.account != account || now() >= proposal.expires {
            return false;
        }
        let set = read::set_of(record);
        set.approvals_of(&proposal) >= set.needed_for(&proposal)
    }

    // ---- the record ------------------------------------------------------

    /// Whether the sender, the account, may change who controls it now:
    /// its control proposal is being sent, or the transaction's own
    /// claims meet the control rule.
    fn has_control(record: &Record, method: &str) -> bool {
        if unsafe { CONTROL_PASS } == record.account.value {
            return true;
        }
        let set = read::set_of(record);
        claims_meet(
            record.account,
            &set,
            set.control as usize,
            // (A change of control: the members stand behind it as owners.)
            OWNER_FLAG,
            &ServiceMethod {
                service: SERVICE,
                method: MethodNumber::from(method),
            },
            &transaction_claims(),
        )
    }

    fn validate(account: AccountNumber, members: &[Member], needed: u8, control: u8) {
        check(members.len() <= MAX_MEMBERS, "too many members");
        let mut approvers = 0;
        for (i, member) in members.iter().enumerate() {
            check(
                (VIEW..=APPROVE).contains(&member.level),
                "a level is 1 (view), 2 (propose) or 3 (approve)",
            );
            check(member.label.len() <= MAX_LABEL_BYTES, "a label is too long");
            match (&member.account, &member.key) {
                (Some(name), None) => {
                    check(
                        *name != account,
                        "an account is not a member of its own record",
                    );
                    if !accounts::Wrapper::call().exists(*name) {
                        abort_message(&format!("member {} does not exist", name));
                    }
                }
                (None, Some(key)) => {
                    check(member.level == APPROVE, "a key is always an approver");
                    check(
                        !key.rawData.is_empty() && key.rawData.len() <= 1024,
                        "a key is empty or too long",
                    );
                }
                _ => abort_message("a member is a key or an account, one of the two"),
            }
            check(
                !members[..i]
                    .iter()
                    .any(|m| m.account == member.account && m.key == member.key),
                "a member is named twice",
            );
            if member.level == APPROVE {
                approvers += 1;
            }
        }
        check(approvers >= 1, "a record has at least one approver");
        check(
            needed >= 1 && needed as usize <= approvers,
            "the approvals needed are from 1 to the number of approvers",
        );
        check(
            control >= needed && control as usize <= approvers,
            "the control rule is from the approvals needed to the number of approvers",
        );
    }

    /// Tells the registry who may act as `account` now, and emits the
    /// change to everybody it concerns. What was told before is the
    /// registry's answer. Only while this service is the account's.
    fn publish(account: AccountNumber, set: &MemberSet) {
        if !read::in_force(account) {
            return;
        }
        let mut new = set.accounts();
        new.truncate(roles::MAX_SET);
        let old: Vec<(AccountNumber, u8)> = roles::Wrapper::call()
            .set(
                account,
                new.iter()
                    .map(|(user, level)| roles::Grant {
                        user: *user,
                        level: *level,
                    })
                    .collect(),
            )
            .into_iter()
            .map(|grant| (grant.user, grant.level))
            .collect();
        let level_in = |list: &[(AccountNumber, u8)], who: AccountNumber| {
            list.iter()
                .find(|(a, _)| *a == who)
                .map(|(_, level)| *level)
        };
        let added: Vec<u64> = new
            .iter()
            .filter(|(a, _)| level_in(&old, *a).is_none())
            .map(|(a, _)| a.value)
            .collect();
        let removed: Vec<u64> = old
            .iter()
            .filter(|(a, _)| level_in(&new, *a).is_none())
            .map(|(a, _)| a.value)
            .collect();
        let changed: Vec<u64> = new
            .iter()
            .filter(|(a, level)| level_in(&old, *a).is_some_and(|was| was != *level))
            .map(|(a, _)| a.value)
            .collect();
        let members = MemberOfTable::read_write();
        for member in &removed {
            members.erase(&(AccountNumber::new(*member), account));
        }
        for member in &added {
            members
                .put(&MemberOf {
                    member: AccountNumber::new(*member),
                    account,
                })
                .unwrap();
        }
        if added.is_empty() && removed.is_empty() && changed.is_empty() {
            return;
        }
        let mut readers: Vec<u64> = old.iter().map(|(a, _)| a.value).collect();
        readers.extend(new.iter().map(|(a, _)| a.value));
        readers.push(account.value);
        events::emit(
            &Event::MembersChanged {
                account: account.value,
                added,
                removed,
                changed,
            },
            &readers,
        );
    }

    /// Takes out of the account's open proposals the approvals and
    /// rejections of whoever is no longer an approver.
    fn drop_votes_of_former_approvers(account: AccountNumber, set: &MemberSet) {
        let approvers = set.approvers();
        let table = ProposalTable::read_write();
        for mut proposal in read::proposals_of(account) {
            let before = (proposal.approvals.len(), proposal.rejections.len());
            proposal.approvals.retain(|a| approvers.contains(&a.member));
            proposal
                .rejections
                .retain(|r| approvers.contains(&r.member));
            if before != (proposal.approvals.len(), proposal.rejections.len()) {
                table.put(&proposal).unwrap();
            }
        }
    }

    /// Sets who controls `account`: its members (each a key or an
    /// account, with a level and a label), the approvals a send needs,
    /// the approvals a change of control needs, whether anyone may view
    /// it, and how long its proposals live when they do not say.
    ///
    /// Sent by the account itself. Once the account is controlled by this
    /// service it is a change of control: it passes only as an action of
    /// a proposal that met the control rule, or in a transaction whose
    /// claims meet it. An account not yet under this service sets its
    /// record first and then selects the service
    /// (`accounts::setManager`), then `refresh`.
    ///
    /// Refused while the account names a definer.
    #[action]
    fn setRecord(
        account: AccountNumber,
        members: Vec<Member>,
        needed: u8,
        control: u8,
        public: bool,
        lifetime: u32,
    ) {
        check(
            get_sender() == account,
            "an account's record is changed by the account itself",
        );
        // The account's owner's to do (gofractally/psibase#2593)
        psibase::services::transact::require_owner_authority();
        let existing = read::record(account);
        if let Some(existing) = &existing {
            check(existing.definer.is_none(), DEFINED);
            if read::in_force(account) {
                check(has_control(existing, "setRecord"), NEEDS_CONTROL);
            }
        }
        validate(account, &members, needed, control);
        check(
            (MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime),
            "the lifetime is out of bounds",
        );
        let record = Record {
            account,
            members,
            needed,
            control,
            public,
            lifetime,
            definer: None,
            changes: existing.map_or(0, |r| r.changes) + 1,
            changed: now(),
        };
        RecordTable::read_write().put(&record).unwrap();
        let set = read::set_of(&record);
        drop_votes_of_former_approvers(account, &set);
        publish(account, &set);
        // Approvals given elsewhere (staged-tx) under the old record are
        // void. (Does nothing unless this service is the account's.)
        accounts::Wrapper::call().incAuthSeq(account);
    }

    /// Names the service that defines this account's members (then no
    /// list is stored here, and the definer is asked each time), or with
    /// none gives the members back to the record: the definer's answer at
    /// that moment becomes the stored list.
    ///
    /// Sent by the account, as a change of control, while it has no
    /// definer; by the definer once it has one.
    #[action]
    fn setDefiner(account: AccountNumber, definer: Option<AccountNumber>) {
        let sender = get_sender();
        let Some(mut record) = read::record(account) else {
            abort_message("account has no record in auth-multi")
        };
        match record.definer {
            Some(current) => check(sender == current, DEFINED),
            None => {
                check(
                    sender == account,
                    "an account's record is changed by the account itself",
                );
                // The account's owner's to do (gofractally/psibase#2593)
                psibase::services::transact::require_owner_authority();
                if read::in_force(account) {
                    check(has_control(&record, "setDefiner"), NEEDS_CONTROL);
                }
            }
        }
        match definer {
            Some(definer) => {
                check(
                    accounts::Wrapper::call().exists(definer),
                    "definer does not exist",
                );
                record.members = Vec::new();
            }
            None => {
                let set = read::set_of(&record);
                validate(account, &set.members, set.needed, set.control);
                record.members = set.members;
                record.needed = set.needed;
                record.control = set.control;
            }
        }
        record.definer = definer;
        record.changes += 1;
        record.changed = now();
        RecordTable::read_write().put(&record).unwrap();
        let set = read::set_of(&record);
        drop_votes_of_former_approvers(account, &set);
        publish(account, &set);
        accounts::Wrapper::call().incAuthSeq(account);
    }

    /// Tells the registry again who the members of `account` are, and
    /// emits what changed since it was last told. Anybody may. For the
    /// account that has just selected this service (its record was made
    /// before, when nothing could be told), and for a definer whose
    /// answer changed.
    #[action]
    fn refresh(account: AccountNumber) {
        let record = controlling(account);
        let set = read::set_of(&record);
        drop_votes_of_former_approvers(account, &set);
        publish(account, &set);
    }

    // ---- what transact and accounts require of an auth service -----------

    /// Yes when the transaction is exactly the send of an approved
    /// proposal of `sender` (it needs no signature), or when `claims`
    /// satisfy enough Approve members, each by a claim of its own: the
    /// control rule's number for an action that changes control.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let Some(record) = read::record(sender) else {
            abort_message("sender has no record in auth-multi")
        };
        if action.service == SERVICE
            && action.method == MethodNumber::from("sendPreApproved")
            && asking().is_empty()
            && is_pre_approved_send(sender, &record, flags)
        {
            return true;
        }
        let set = read::set_of(&record);
        // (Asked as the owner about an action the account sends to its
        // manager, where that is another service: the transaction service
        // asks the owner about such an action, and it is a change of
        // control. The account's row is read only for a question asked
        // as the owner.)
        let needed = if is_control(action.service, action.method)
            || (flags & OWNER_FLAG != 0 && sent_to_another_manager(sender, action.service))
        {
            set.control
        } else {
            set.needed
        };
        claims_meet(sender, &set, needed as usize, flags, &action, &claims)
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(
            read::record(user).is_some(),
            "account has no record in auth-multi: setRecord first",
        );
    }

    /// The Approve members that are accounts. (For transact's walk of who
    /// stands behind an account.)
    #[action]
    #[allow(unused_variables)]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        read::record(sender).map_or(Vec::new(), |record| read::set_of(&record).approvers())
    }

    /// Whether `service` is the manager of `account` and is not this
    /// service: an action the account sends there is its owner's, so where
    /// this service is the owner it is a change of control. (It is true
    /// only where this service is NOT the account's manager: the threshold
    /// of what an account under this service sends to it does not move.)
    fn sent_to_another_manager(account: AccountNumber, service: AccountNumber) -> bool {
        service != SERVICE
            && accounts::Wrapper::call().exists(account)
            && accounts::Wrapper::call().getAuthOf(account) == service
    }

    fn needed_for_method(
        sender: AccountNumber,
        set: &MemberSet,
        method: &Option<ServiceMethod>,
    ) -> usize {
        match method {
            Some(method)
                if is_control(method.service, method.method)
                    || sent_to_another_manager(sender, method.service) =>
            {
                set.control as usize
            }
            _ => set.needed as usize,
        }
    }

    /// Whether enough Approve members are among `authorizers`.
    #[action]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        read::record(sender).is_some_and(|record| {
            let set = read::set_of(&record);
            set.count_among(&authorizers) >= needed_for_method(sender, &set, &method)
        })
    }

    /// Whether so many Approve members are among `rejecters` that the
    /// approvals needed can no longer be reached.
    #[action]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        read::record(sender).is_some_and(|record| {
            let set = read::set_of(&record);
            set.count_among(&rejecters) + needed_for_method(sender, &set, &method)
                > set.approvers().len()
        })
    }

    // ---- proposals ---------------------------------------------------------

    fn tell(event: Event, set: &MemberSet, proposal: &Proposal) {
        let mut readers: Vec<u64> = set.accounts().iter().map(|(a, _)| a.value).collect();
        readers.truncate(event_wire::MAX_READERS - 2);
        readers.push(proposal.proposer.value);
        readers.push(proposal.account.value);
        events::emit(&event, &readers);
    }

    /// Erases the proposal and keeps how it ended, the last `MAX_CLOSED`
    /// of its account.
    fn close(proposal: &Proposal, outcome: u8, by: AccountNumber, closeReason: String) {
        ProposalTable::read_write().erase(&proposal.id);
        let table = ClosedTable::read_write();
        let work = WorkTable::read_write();
        let kept = read::closed_of(proposal.account);
        if kept.len() >= MAX_CLOSED {
            for old in &kept[..kept.len() + 1 - MAX_CLOSED] {
                table.erase(&(old.account, old.id));
                for hash in &old.hashes {
                    work.erase(&(old.account, *hash, old.id));
                }
            }
        }
        let hashes = action_hashes(&proposal.actions);
        for hash in &hashes {
            work.put(&Work {
                account: proposal.account,
                hash: *hash,
                id: proposal.id,
                state: if outcome == EXECUTED { SENT } else { DECLINED },
            })
            .unwrap();
        }
        table
            .put(&Closed {
                account: proposal.account,
                id: proposal.id,
                outcome,
                by,
                when: now(),
                proposer: proposal.proposer,
                reason: proposal.reason.clone(),
                closeReason,
                proposed: proposal.proposed,
                control: proposal.control,
                approvals: proposal.approvals.clone(),
                rejections: proposal.rejections.clone(),
                methods: proposal.actions.iter().map(method_of).collect(),
                hashes,
            })
            .unwrap();
    }

    /// Stores `actions` to be sent as `account`, with the reason the
    /// other members are shown. Sent by a Propose or Approve member, as
    /// itself; an Approve member's proposal carries its approval. It can
    /// be approved and sent for `lifetime` seconds (none: the record's
    /// setting). Nothing is sent here, whatever the approvals needed:
    /// the send is `sendPreApproved`. Returns the proposal's number.
    #[action]
    fn propose(
        account: AccountNumber,
        actions: Vec<Action>,
        reason: String,
        lifetime: Option<u32>,
    ) -> u64 {
        let sender = get_sender();
        let record = controlling(account);
        let set = read::set_of(&record);
        let level = set.level_of(sender);
        check(level != VIEW, ONLY_VIEW);
        check(level >= PROPOSE, NOT_PROPOSER);
        check(!actions.is_empty(), "a proposal has at least one action");
        check(actions.len() <= MAX_ACTIONS, "too many actions");
        let bytes: usize = actions.iter().map(|action| action.rawData.len()).sum();
        check(bytes <= MAX_ACTION_BYTES, "the actions are too large");
        check(
            actions.iter().all(|action| action.sender == account),
            "a proposal's actions are sent by the account",
        );
        check(reason.len() <= MAX_REASON_BYTES, "the reason is too long");
        let lifetime = lifetime.unwrap_or(record.lifetime);
        check(
            (MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime),
            "the lifetime is out of bounds",
        );
        check(
            read::proposals_of(account).len() < MAX_OPEN,
            "the account has too many open proposals",
        );

        let ids = NextIdTable::read_write();
        let id = ids.get_index_pk().get(&()).map_or(1, |row| row.next);
        ids.put(&NextId { next: id + 1 }).unwrap();

        let now = now();
        let approvals = if level == APPROVE {
            vec![Approval {
                member: sender,
                when: now,
                keys: transaction_claims().iter().map(claim_number).collect(),
            }]
        } else {
            Vec::new()
        };
        let proposal = Proposal {
            id,
            account,
            proposer: sender,
            reason,
            control: actions
                .iter()
                .any(|action| is_control(action.service, action.method)),
            actions,
            approvals,
            rejections: Vec::new(),
            proposed: now,
            expires: now + lifetime,
        };
        ProposalTable::read_write().put(&proposal).unwrap();
        for hash in action_hashes(&proposal.actions) {
            WorkTable::read_write()
                .put(&Work {
                    account,
                    hash,
                    id,
                    state: DECIDING,
                })
                .unwrap();
        }
        tell(
            Event::Proposed {
                id,
                account: account.value,
                actor: sender.value,
            },
            &set,
            &proposal,
        );
        id
    }

    /// The sender, an Approve member of the proposal's account, approves
    /// it, as itself. Returns whether the approvals it needs are now
    /// there: then anybody may push the send, `sendPreApproved`.
    #[action]
    fn approve(id: u64) -> bool {
        let sender = get_sender();
        let mut proposal = proposal(id);
        check(now() < proposal.expires, EXPIRED_TEXT);
        let set = read::set_of(&controlling(proposal.account));
        check(set.level_of(sender) == APPROVE, NOT_APPROVER);
        check(
            !proposal.approvals.iter().any(|a| a.member == sender),
            "already approved",
        );
        proposal.approvals.push(Approval {
            member: sender,
            when: now(),
            keys: transaction_claims().iter().map(claim_number).collect(),
        });
        proposal.rejections.retain(|r| r.member != sender);
        ProposalTable::read_write().put(&proposal).unwrap();
        tell(
            Event::Approved {
                id,
                account: proposal.account.value,
                actor: sender.value,
            },
            &set,
            &proposal,
        );
        set.approvals_of(&proposal) >= set.needed_for(&proposal)
    }

    /// The send of an approved proposal. Sent by the proposal's ACCOUNT,
    /// as the one action of a transaction that needs no signature
    /// (`checkAuthSys` accepts exactly that), so the account is billed.
    /// Aborts unless the proposal has the approvals it needs now;
    /// otherwise erases it and runs its actions as the account, in
    /// order. If one of them aborts, so does this, and the proposal and
    /// its approvals stay.
    #[action]
    fn sendPreApproved(id: u64) {
        let proposal = proposal(id);
        if get_sender() != proposal.account {
            abort_message(&format!(
                "not authorized: the send is the account's own: {} -> auth-multi::sendPreApproved",
                proposal.account
            ));
        }
        check(now() < proposal.expires, EXPIRED_TEXT);
        let set = read::set_of(&controlling(proposal.account));
        let (have, needed) = (set.approvals_of(&proposal), set.needed_for(&proposal));
        if have < needed {
            abort_message(&format!(
                "proposal is not approved: {} of {} approvals",
                have, needed
            ));
        }
        close(&proposal, EXECUTED, AccountNumber::new(0), String::new());
        tell(
            Event::Sent {
                id,
                account: proposal.account.value,
                actor: 0,
            },
            &set,
            &proposal,
        );
        // This service is the account's auth service: transact asks
        // nothing more for an action the account sends.
        let pass = unsafe { CONTROL_PASS };
        if proposal.control {
            unsafe { CONTROL_PASS = proposal.account.value }
        }
        for action in proposal.actions {
            transact::Wrapper::call().runAs(action, Vec::new());
        }
        unsafe { CONTROL_PASS = pass }
    }

    /// The sender, an Approve member, rejects the proposal with a reason
    /// (taking back its approval if it gave one). Once so many have
    /// rejected that the approvals needed can no longer be reached, the
    /// proposal is closed as rejected.
    #[action]
    fn reject(id: u64, reason: String) {
        let sender = get_sender();
        let mut proposal = proposal(id);
        check(now() < proposal.expires, EXPIRED_TEXT);
        check(reason.len() <= MAX_REASON_BYTES, "the reason is too long");
        let set = read::set_of(&controlling(proposal.account));
        check(set.level_of(sender) == APPROVE, NOT_APPROVER);
        check(
            !proposal.rejections.iter().any(|r| r.member == sender),
            "already rejected",
        );
        proposal.rejections.push(Rejection {
            member: sender,
            when: now(),
            reason: reason.clone(),
        });
        proposal.approvals.retain(|a| a.member != sender);
        let approvers = set.approvers();
        let rejecting = approvers
            .iter()
            .filter(|m| proposal.rejections.iter().any(|r| r.member == **m))
            .count();
        let closed = rejecting + set.needed_for(&proposal) > approvers.len();
        if closed {
            close(&proposal, REJECTED, sender, reason);
        } else {
            ProposalTable::read_write().put(&proposal).unwrap();
        }
        tell(
            Event::Rejected {
                id,
                account: proposal.account.value,
                actor: sender.value,
                closed,
            },
            &set,
            &proposal,
        );
    }

    /// The proposer takes its proposal back: it is closed as withdrawn.
    #[action]
    fn withdraw(id: u64) {
        let sender = get_sender();
        let proposal = proposal(id);
        check(
            proposal.proposer == sender,
            "not authorized: only the proposer withdraws a proposal",
        );
        close(&proposal, WITHDRAWN, sender, String::new());
        if let Some(record) = read::controlling(proposal.account) {
            tell(
                Event::Withdrawn {
                    id,
                    account: proposal.account.value,
                    actor: sender.value,
                },
                &read::set_of(&record),
                &proposal,
            );
        }
    }

    /// Closes proposals that have expired, at most `most` (and at most
    /// `MAX_SWEEP`). Anybody may. Returns how many.
    #[action]
    fn sweep(most: u32) -> u32 {
        let now = now();
        let mut swept = 0;
        while swept < most.min(MAX_SWEEP) {
            let Some(proposal) = ProposalTable::read()
                .get_index_by_expiry()
                .range(..=(now, u64::MAX))
                .next()
            else {
                break;
            };
            close(&proposal, EXPIRED, AccountNumber::new(0), String::new());
            if let Some(record) = read::controlling(proposal.account) {
                tell(
                    Event::Expired {
                        id: proposal.id,
                        account: proposal.account.value,
                        actor: 0,
                    },
                    &read::set_of(&record),
                    &proposal,
                );
            }
            swept += 1;
        }
        swept
    }

    // ---- reads ---------------------------------------------------------------

    /// What the roles menu shows of `role` for `person`
    /// (`roles::RoleInfo`, the action any auth service may have): whether
    /// the account is public, how many of its proposals wait for the
    /// person's approval, and how many are approved and only wait to be
    /// sent. Answered to the person and to the registry's query
    /// service (`roles+1`), which answers a person about itself and
    /// about the accounts it may act as.
    #[action]
    fn roleInfo(role: AccountNumber, person: AccountNumber) -> RoleInfo {
        let sender = get_sender();
        check(
            sender == person || sender == roles::QUERY_SERVICE,
            "not authorized: a person is answered about itself",
        );
        RoleInfo {
            public: read::controlling(role).is_some_and(|record| record.public),
            waiting: read::waiting_count(person, role, now()),
            ready: read::ready(person, role, now()).len() as u32,
        }
    }

    /// The level at which `person` may act as `role`: 0 none, 1 view,
    /// 2 propose, 3 approve. Anyone is at least a viewer of an account
    /// that is public.
    ///
    /// Answered to `person` itself, to `role`, and to a member of
    /// `role`; anybody else is refused, in the same words whatever the
    /// answer would have been.
    #[action]
    fn mayAct(role: AccountNumber, person: AccountNumber) -> u8 {
        let sender = get_sender();
        let Some(record) = read::controlling(role) else {
            check(sender == person || sender == role, NOT_PROPOSER);
            return NONE;
        };
        let set = read::set_of(&record);
        check(
            sender == person || sender == role || set.level_of(sender) != NONE,
            NOT_PROPOSER,
        );
        let level = set.level_of(person);
        if level == NONE && record.public {
            VIEW
        } else {
            level
        }
    }
}

#[cfg(test)]
mod tests;
