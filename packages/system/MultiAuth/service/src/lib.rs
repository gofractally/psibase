//! `auth-multi`: N of M accounts control an account (PROTOTYPE,
//! gofractally/psibase#2536).
//!
//! An account that selects this auth service is controlled by a set of
//! member accounts and a threshold N. It is exercised in two ways, both of
//! which are this service's own:
//!
//! - directly: a transaction whose sender is the account passes when at
//!   least N members' OWN auth services accept the transaction's claims
//!   (each member is asked as `auth-delg` asks its owner). Members are
//!   counted as accounts: a key that two member accounts both accept
//!   counts for both.
//! - by proposal: a member stores actions with a reason; members approve
//!   as themselves; when N current members have approved, this service
//!   issues the stored actions through `transact::runAs`, in the approving
//!   transaction. Nothing here uses `staged-tx`.
//!
//! Who sets the set: the account itself (so: its members, through either
//! path), unless the account named a `definer`, a service that then alone
//! sets it (the producers service for the producers' authority).
//!
//! Each member of a set that is in force is published in `roles`, the
//! registry that answers "which accounts may this user act as".

pub mod events;

/// The most members a set may have: the direct path asks each of them.
pub const MAX_MEMBERS: usize = 32;
/// The most actions a proposal may hold.
pub const MAX_ACTIONS: usize = 16;
/// The most bytes of action arguments a proposal may hold, all together.
pub const MAX_ACTION_BYTES: usize = 64 * 1024;
/// The most bytes of a proposal's reason.
pub const MAX_REASON_BYTES: usize = 512;
/// A proposal lives at least this long, and at most that long (seconds).
pub const MIN_LIFETIME: u32 = 60;
pub const MAX_LIFETIME: u32 = 30 * 24 * 60 * 60;
/// The most proposals one `sweep` erases.
pub const MAX_SWEEP: u32 = 32;

/// The answers of `mayAct`. `R` (read only) is not given by this service:
/// what it would mean is open.
pub const NO: u8 = 0;
pub const R: u8 = 1;
pub const RW: u8 = 2;

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    /// The accounts that control `account`, and how many of them it takes.
    #[table(name = "AuthSetTable", index = 0)]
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
    pub struct AuthSet {
        #[primary_key]
        pub account: AccountNumber,
        pub members: Vec<AccountNumber>,
        pub threshold: u8,
        /// The service that alone sets this account's set, if it named one.
        pub definer: Option<AccountNumber>,
    }

    /// The same sets, by member: which accounts `member` is a member of.
    #[table(name = "MemberTable", index = 1)]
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
    pub struct Member {
        pub member: AccountNumber,
        pub account: AccountNumber,
    }
    impl Member {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.member, self.account)
        }
    }

    /// Actions a member wants issued as `account`, while they wait for
    /// approvals. Erased when issued, rejected, withdrawn or swept.
    #[table(name = "ProposalTable", index = 2)]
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
    pub struct Proposal {
        #[primary_key]
        pub id: u64,
        pub account: AccountNumber,
        pub proposer: AccountNumber,
        pub reason: String,
        /// Issued as they are; never read here beyond who sends them.
        pub actions: Vec<Action>,
        /// Who approved and who rejected, as recorded. What counts is the
        /// part of each that is in the account's set when it is counted.
        pub approvals: Vec<AccountNumber>,
        pub rejections: Vec<AccountNumber>,
        /// The block time (seconds) from which it can no longer be approved.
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

// (`recursive`: a member may itself be controlled by this service, so
// checkAuthSys is entered while it runs; and an issued action may be one of
// this service's own, sent by the account. No action keeps a row in memory
// across a call it makes: a proposal is erased before its actions run.)
#[psibase::service(name = "auth-multi", recursive = true, tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::events::{self, Event};
    use crate::tables::*;
    use crate::*;
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::{accounts, transact};
    use psibase::*;

    const NOT_MEMBER: &str = "not authorized: only a member of the account's set";
    const ONLY_SELF: &str = "not authorized: an account is answered about itself";
    const NO_PROPOSAL: &str = "no such proposal";
    const EXPIRED: &str = "proposal expired";

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn auth_set(account: AccountNumber) -> Option<AuthSet> {
        AuthSetTable::read().get_index_pk().get(&account)
    }

    /// Whether `account` has selected this service. (A row is only ever
    /// made by the account itself, so an account with a row exists.)
    fn in_force(account: AccountNumber) -> bool {
        accounts::Wrapper::call().getAuthOf(account) == get_service()
    }

    /// The set of an account this service controls now.
    fn controlling_set(account: AccountNumber) -> AuthSet {
        match auth_set(account) {
            Some(set) if in_force(account) => set,
            _ => abort_message("account is not controlled by auth-multi"),
        }
    }

    /// How many members of `set` are among `accounts`: each member once.
    fn count(set: &AuthSet, accounts: &[AccountNumber]) -> usize {
        set.members.iter().filter(|m| accounts.contains(m)).count()
    }

    fn now() -> u32 {
        transact::Wrapper::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks() as u32
    }

    fn proposal(id: u64) -> Proposal {
        match ProposalTable::read().get_index_pk().get(&id) {
            Some(proposal) => proposal,
            None => abort_message(NO_PROPOSAL),
        }
    }

    fn tell(event: Event, set: &AuthSet, proposal: &Proposal) {
        let mut readers: Vec<u64> = set.members.iter().map(|m| m.value).collect();
        readers.push(proposal.proposer.value);
        events::emit(&event, &readers);
    }

    // ---- the set -------------------------------------------------------

    /// Sets the accounts that control `account` and how many it takes.
    /// Sent by the account itself; or, if the account named a definer, by
    /// the definer and nobody else. An account not yet under this service
    /// sets its row first and then selects the service
    /// (`accounts::setAuthServ`), as with `auth-sig`.
    #[action]
    fn setAuth(account: AccountNumber, members: Vec<AccountNumber>, threshold: u8) {
        let sender = get_sender();
        let existing = auth_set(account);
        let definer = existing.as_ref().and_then(|set| set.definer);
        match definer {
            Some(definer) => check(
                sender == definer,
                "only the definer of this account's set may change it",
            ),
            None => check(
                sender == account,
                "an account's set is changed by the account itself",
            ),
        }

        check(!members.is_empty(), "a set has at least one member");
        check(members.len() <= MAX_MEMBERS, "too many members");
        check(
            threshold >= 1 && threshold as usize <= members.len(),
            "the threshold is from 1 to the number of members",
        );
        for (i, member) in members.iter().enumerate() {
            check(
                *member != account,
                "an account is not a member of its own set",
            );
            check(!members[..i].contains(member), "a member is named twice");
            if !accounts::Wrapper::call().exists(*member) {
                abort_message(&format!("member {} does not exist", member));
            }
        }

        let by_member = MemberTable::read_write();
        if let Some(old) = &existing {
            for member in &old.members {
                by_member.erase(&(*member, account));
            }
        }
        for member in &members {
            by_member
                .put(&Member {
                    member: *member,
                    account,
                })
                .unwrap();
        }
        // The registry of roles follows the set, while this service is the
        // account's auth service (an account that has not selected it yet
        // is published by `refresh`, once it has).
        if in_force(account) {
            if let Some(old) = &existing {
                for member in old.members.iter().filter(|m| !members.contains(m)) {
                    roles::Wrapper::call().tell(*member, account, false);
                }
            }
            for member in &members {
                roles::Wrapper::call().tell(*member, account, true);
            }
        }
        AuthSetTable::read_write()
            .put(&AuthSet {
                account,
                members,
                threshold,
                definer,
            })
            .unwrap();
        // Approvals given elsewhere (staged-tx) under the old set are void.
        // (Does nothing unless this service is the account's auth service.)
        accounts::Wrapper::call().incAuthSeq(account);
    }

    /// Says again, in the registry of roles, who the members of
    /// `account`'s set are. Anybody may. For the account that has just
    /// selected this service (its set was made before, when nothing could
    /// be said), and to say it again at any time.
    #[action]
    fn refresh(account: AccountNumber) {
        for member in controlling_set(account).members {
            roles::Wrapper::call().tell(member, account, true);
        }
    }

    /// Names the service that alone sets this account's set, or (with
    /// none) gives the set back to the account. Sent by the account while
    /// it has no definer; by the definer once it has one.
    #[action]
    fn setDefiner(account: AccountNumber, definer: Option<AccountNumber>) {
        let sender = get_sender();
        let Some(mut set) = auth_set(account) else {
            abort_message("account has no set in auth-multi")
        };
        match set.definer {
            Some(current) => check(
                sender == current,
                "only the definer of this account's set may change it",
            ),
            None => check(
                sender == account,
                "an account's set is changed by the account itself",
            ),
        }
        if let Some(definer) = definer {
            check(
                accounts::Wrapper::call().exists(definer),
                "definer does not exist",
            );
        }
        set.definer = definer;
        AuthSetTable::read_write().put(&set).unwrap();
    }

    /// Whether the sender is the definer of `account`'s set. (For a
    /// definer to learn whether its update is wanted.)
    #[action]
    fn isDefiner(account: AccountNumber) -> bool {
        auth_set(account).is_some_and(|set| set.definer == Some(get_sender()))
    }

    // ---- what transact and accounts require of an auth service -----------

    /// At least N members' own auth services accept these claims.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let Some(set) = auth_set(sender) else {
            abort_message("sender has no set in auth-multi")
        };
        let mut accepted = 0;
        for member in &set.members {
            let auth = accounts::Wrapper::call().getAuthOf(*member);
            if AuthWrapper::call_to(auth).checkAuthSys(
                flags,
                *member,
                action.clone(),
                claims.clone(),
            ) {
                accepted += 1;
                if accepted >= set.threshold as usize {
                    return true;
                }
            }
        }
        false
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(
            auth_set(user).is_some(),
            "account has no set in auth-multi: setAuth first",
        );
    }

    /// The members. (For transact's walk of who stands behind an account.)
    #[action]
    #[allow(unused_variables)]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        auth_set(sender).map_or(Vec::new(), |set| set.members)
    }

    /// Whether at least N members are among `authorizers`.
    #[action]
    #[allow(unused_variables)]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        auth_set(sender).is_some_and(|set| count(&set, &authorizers) >= set.threshold as usize)
    }

    /// Whether so many members are among `rejecters` that N can no longer
    /// be reached.
    #[action]
    #[allow(unused_variables)]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        auth_set(sender)
            .is_some_and(|set| count(&set, &rejecters) > set.members.len() - set.threshold as usize)
    }

    // ---- proposals -----------------------------------------------------

    /// Issues one stored action. An action the account itself sends is run
    /// as the account: this service is its auth service, and transact asks
    /// nothing more. An action of another sender is run by the account:
    /// transact then decides whether the account may act for that sender
    /// (as it does for an account that `auth-delg` gives to this one).
    fn run(account: AccountNumber, action: Action) {
        let action = if action.sender == account {
            action
        } else {
            transact::Wrapper::pack_from(account).runAs(action, Vec::new())
        };
        transact::Wrapper::call().runAs(action, Vec::new());
    }

    /// Erases the proposal, then issues its actions in order. If one of
    /// them aborts, so does the transaction that brought the last
    /// approval, and the proposal stays as it was before it.
    fn issue(set: &AuthSet, proposal: Proposal) {
        ProposalTable::read_write().erase(&proposal.id);
        tell(
            Event::Issued {
                id: proposal.id,
                account: proposal.account.value,
                actor: get_sender().value,
            },
            set,
            &proposal,
        );
        let account = proposal.account;
        for action in proposal.actions {
            run(account, action);
        }
    }

    /// Stores `actions` to be issued as `account` (or by it, for actions
    /// of other senders), with the reason the other members are shown.
    /// Sent by a member, whose approval it is too: with a threshold of 1
    /// the actions are issued at once. It can be approved for `lifetime`
    /// seconds. Returns the proposal's number.
    #[action]
    fn propose(account: AccountNumber, actions: Vec<Action>, reason: String, lifetime: u32) -> u64 {
        let sender = get_sender();
        let set = controlling_set(account);
        check(set.members.contains(&sender), NOT_MEMBER);
        check(!actions.is_empty(), "a proposal has at least one action");
        check(actions.len() <= MAX_ACTIONS, "too many actions");
        let bytes: usize = actions.iter().map(|action| action.rawData.len()).sum();
        check(bytes <= MAX_ACTION_BYTES, "the actions are too large");
        check(reason.len() <= MAX_REASON_BYTES, "the reason is too long");
        check(
            (MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime),
            "the lifetime is out of bounds",
        );

        let ids = NextIdTable::read_write();
        let id = ids.get_index_pk().get(&()).map_or(1, |row| row.next);
        ids.put(&NextId { next: id + 1 }).unwrap();

        let proposal = Proposal {
            id,
            account,
            proposer: sender,
            reason,
            actions,
            approvals: vec![sender],
            rejections: Vec::new(),
            expires: now() + lifetime,
        };
        tell(
            Event::Proposed {
                id,
                account: account.value,
                actor: sender.value,
            },
            &set,
            &proposal,
        );
        if count(&set, &proposal.approvals) >= set.threshold as usize {
            issue(&set, proposal);
        } else {
            ProposalTable::read_write().put(&proposal).unwrap();
        }
        id
    }

    /// The sender, a member of the proposal's account, approves it. When N
    /// members of the set as it is NOW have approved, the actions are
    /// issued in this transaction and the proposal is erased.
    #[action]
    fn approve(id: u64) {
        let sender = get_sender();
        let mut proposal = proposal(id);
        check(now() < proposal.expires, EXPIRED);
        let set = controlling_set(proposal.account);
        check(set.members.contains(&sender), NOT_MEMBER);
        check(!proposal.approvals.contains(&sender), "already approved");
        proposal.approvals.push(sender);
        proposal.rejections.retain(|account| *account != sender);
        tell(
            Event::Approved {
                id,
                account: proposal.account.value,
                actor: sender.value,
            },
            &set,
            &proposal,
        );
        if count(&set, &proposal.approvals) >= set.threshold as usize {
            issue(&set, proposal);
        } else {
            ProposalTable::read_write().put(&proposal).unwrap();
        }
    }

    /// The sender, a member, rejects the proposal (taking back its
    /// approval if it gave one). Once so many members have rejected that N
    /// approvals can no longer be reached, the proposal is erased.
    #[action]
    fn reject(id: u64) {
        let sender = get_sender();
        let mut proposal = proposal(id);
        check(now() < proposal.expires, EXPIRED);
        let set = controlling_set(proposal.account);
        check(set.members.contains(&sender), NOT_MEMBER);
        check(!proposal.rejections.contains(&sender), "already rejected");
        proposal.rejections.push(sender);
        proposal.approvals.retain(|account| *account != sender);
        let erased = count(&set, &proposal.rejections) > set.members.len() - set.threshold as usize;
        if erased {
            ProposalTable::read_write().erase(&id);
        } else {
            ProposalTable::read_write().put(&proposal).unwrap();
        }
        tell(
            Event::Rejected {
                id,
                account: proposal.account.value,
                actor: sender.value,
                erased,
            },
            &set,
            &proposal,
        );
    }

    /// The proposer takes its proposal back: it is erased.
    #[action]
    fn withdraw(id: u64) {
        let sender = get_sender();
        let proposal = proposal(id);
        check(
            proposal.proposer == sender,
            "not authorized: only the proposer withdraws a proposal",
        );
        ProposalTable::read_write().erase(&id);
        if let Some(set) = auth_set(proposal.account) {
            tell(
                Event::Withdrawn {
                    id,
                    account: proposal.account.value,
                    actor: sender.value,
                },
                &set,
                &proposal,
            );
        }
    }

    /// Erases proposals that have expired, at most `most` (and at most
    /// `MAX_SWEEP`). Anybody may. Returns how many.
    #[action]
    fn sweep(most: u32) -> u32 {
        let table = ProposalTable::read_write();
        let now = now();
        let mut swept = 0;
        while swept < most.min(MAX_SWEEP) {
            let Some(proposal) = table.get_index_by_expiry().range(..=(now, u64::MAX)).next()
            else {
                break;
            };
            table.erase(&proposal.id);
            if let Some(set) = auth_set(proposal.account) {
                tell(
                    Event::Expired {
                        id: proposal.id,
                        account: proposal.account.value,
                        actor: 0,
                    },
                    &set,
                    &proposal,
                );
            }
            swept += 1;
        }
        swept
    }

    // ---- reads: each answers the sender about itself --------------------

    /// May `who` act as `account`: `NO` (0) or `RW` (2). `RW`: `who` is a
    /// member of the set that controls the account now (alone if the
    /// threshold is 1, otherwise by proposing and approving). Answered to
    /// `who` only.
    #[action]
    fn mayAct(account: AccountNumber, who: AccountNumber) -> u8 {
        check(get_sender() == who, ONLY_SELF);
        match auth_set(account) {
            Some(set) if set.members.contains(&who) && in_force(account) => RW,
            _ => NO,
        }
    }

    fn roles_of(who: AccountNumber) -> Vec<AccountNumber> {
        MemberTable::read()
            .get_index_pk()
            .range((who, AccountNumber::MIN)..=(who, AccountNumber::MAX))
            .map(|row| row.account)
            .filter(|account| in_force(*account))
            .collect()
    }

    /// The accounts `who` is a member of the controlling set of. Answered
    /// to `who` only.
    #[action]
    fn rolesOf(who: AccountNumber) -> Vec<AccountNumber> {
        check(get_sender() == who, ONLY_SELF);
        roles_of(who)
    }

    /// The set of `account`. Answered to its members, to the account and
    /// to its definer; anybody else is refused in the same words whether
    /// or not the account has a set.
    #[action]
    fn getAuth(account: AccountNumber) -> AuthSet {
        let sender = get_sender();
        match auth_set(account) {
            Some(set)
                if sender == account
                    || set.definer == Some(sender)
                    || set.members.contains(&sender) =>
            {
                set
            }
            _ => abort_message(NOT_MEMBER),
        }
    }

    /// The proposals `who` may still approve: of every account it is a
    /// member of, those not expired that it has not approved. With the
    /// reason, the proposer, the actions and who approved. Answered to
    /// `who` only.
    #[action]
    fn awaiting(who: AccountNumber) -> Vec<Proposal> {
        check(get_sender() == who, ONLY_SELF);
        let now = now();
        let table = ProposalTable::read();
        let mut result = Vec::new();
        for account in roles_of(who) {
            result.extend(
                table
                    .get_index_by_account()
                    .range((account, 0)..=(account, u64::MAX))
                    .filter(|p| now < p.expires && !p.approvals.contains(&who)),
            );
        }
        result
    }

    /// The proposals of `account`. Answered to its members only; anybody
    /// else is refused in the same words whether or not there are any.
    #[action]
    fn proposalsOf(account: AccountNumber) -> Vec<Proposal> {
        let sender = get_sender();
        match auth_set(account) {
            Some(set) if set.members.contains(&sender) => {}
            _ => abort_message(NOT_MEMBER),
        }
        ProposalTable::read()
            .get_index_by_account()
            .range((account, 0)..=(account, u64::MAX))
            .collect()
    }
}

#[cfg(test)]
mod tests;
