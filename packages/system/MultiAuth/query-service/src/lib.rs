//! `auth-multi+1`: what the pages of a shared account read
//! (gofractally/psibase#2536).
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`).
//!
//! WHO IS ANSWERED (default deny; a refusal is the field's error, in the
//! same words whether or not there is anything to refuse):
//!
//! - `mayAct(role, person)`: the person about itself; a member of the
//!   role, and the role, about anybody.
//! - `record(account)`: a member of the account (any level) and the
//!   account, in full. Where the account is public anybody is answered,
//!   WITHOUT the member list (`membersHidden`).
//! - `proposalsOf`, `proposal`, `history`: a member of the account (any
//!   level: a viewer sees what the account sees) and the account.
//! - `awaiting`, `proposedBy`, `waitingCount`, `sendOutcome`: the person
//!   about itself.
//!
//! A request another app's page passes on is answered as nobody.
//!
//! Levels and outcomes are words (`none`, `view`, `propose`, `approve`;
//! `executed`, `rejected`, `expired`, `withdrawn`). An action's
//! arguments are hex text, as they are in every GraphQL answer of the
//! chain; in a pql answer they are the same field.
#![allow(non_snake_case)]

#[psibase::service(name = "auth-multi+1")]
mod service {
    use auth_multi::tables::{Closed, Proposal, Record};
    use auth_multi::{level_word, outcome_word, read, MemberSet};
    use auth_multi::{APPROVE, MAX_DEPTH, NONE, PROPOSE, VIEW};
    use psibase::services::{http_server, transact};
    use psibase::*;
    use roles::tables::RoleTable;

    const SIGN_IN: &str = "not authorized: sign in to be answered about yourself";
    const ONLY_SELF: &str = "not authorized: a person is answered about itself";
    const NOT_MEMBER: &str = "not authorized: only a member of the account";

    type Answer<T> = Result<T, String>;

    fn time(seconds: u32) -> TimePointSec {
        TimePointSec::from_ticks(seconds as i64)
    }

    fn now() -> u32 {
        transact::Wrapper::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks() as u32
    }

    /// One member: an account, or a key (its verifier service and the
    /// public key as hex text).
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MemberView {
        account: Option<AccountNumber>,
        keyService: Option<AccountNumber>,
        key: Option<String>,
        /// `view`, `propose` or `approve`.
        level: String,
        label: String,
    }

    /// Who controls an account.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct RecordView {
        account: AccountNumber,
        /// `ok`. (Paused and frozen are `auth-sig`'s, not built here.)
        status: String,
        /// Empty when hidden from the asker (`membersHidden`).
        members: Vec<MemberView>,
        membersHidden: bool,
        /// The service that defines the members, when it is not the
        /// record: then they cannot be edited here.
        definedBy: Option<AccountNumber>,
        approvalsNeeded: u32,
        /// How many members may approve (keys and accounts).
        approvers: u32,
        public: bool,
        /// Approvals a change of control needs.
        controlNeeded: u32,
        /// How long a proposal lives when it does not say, in seconds.
        lifetime: u32,
        /// How many times the record was set, and when last.
        changes: u32,
        changed: TimePointSec,
        /// The asker's own level.
        yourLevel: String,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct ApprovalView {
        member: AccountNumber,
        when: TimePointSec,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct RejectionView {
        member: AccountNumber,
        when: TimePointSec,
        reason: String,
    }

    /// One agreement a send needs: an account and where it stands.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct StepView {
        account: AccountNumber,
        have: u32,
        needed: u32,
        /// The open proposal of that account in which it is deciding.
        proposal: Option<u64>,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct ActionView {
        sender: AccountNumber,
        service: AccountNumber,
        method: String,
        /// The packed arguments, as hex text.
        rawData: String,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct ProposalView {
        id: u64,
        account: AccountNumber,
        /// The accounts this one acts for, nearest first, when its
        /// action is to propose or to approve at another account.
        onBehalfOf: Vec<AccountNumber>,
        /// The proposal (of another account) that this one would
        /// approve.
        pointsAt: Option<u64>,
        proposer: AccountNumber,
        reason: String,
        proposed: TimePointSec,
        expires: TimePointSec,
        expired: bool,
        /// It changes who controls the account.
        control: bool,
        approved: Vec<ApprovalView>,
        rejected: Vec<RejectionView>,
        canStillApprove: Vec<AccountNumber>,
        approvalsNeeded: u32,
        /// The approvals that count now.
        approvals: u32,
        /// The approvals needed are there: anybody may push the send.
        complete: bool,
        /// The agreements, innermost deciding accounts first, this
        /// account's own last. Then it is sent as `sentAs`.
        steps: Vec<StepView>,
        sentAs: AccountNumber,
        actions: Vec<ActionView>,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MethodView {
        service: AccountNumber,
        method: String,
    }

    /// How a proposal ended.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct ClosedView {
        id: u64,
        account: AccountNumber,
        /// `executed`, `rejected`, `expired` or `withdrawn`.
        outcome: String,
        /// Who ended it: the last to reject, or the proposer who
        /// withdrew. Nobody for a send and for an expiry.
        by: Option<AccountNumber>,
        when: TimePointSec,
        proposer: AccountNumber,
        reason: String,
        /// The reason of the rejection that ended it.
        closeReason: String,
        proposed: TimePointSec,
        control: bool,
        approved: Vec<ApprovalView>,
        rejected: Vec<RejectionView>,
        /// Which methods it called, or would have.
        methods: Vec<MethodView>,
    }

    /// What a send by a person in a role would be.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SendOutcome {
        /// `refused`, `propose`, `propose-and-approve` or
        /// `approve-and-send`.
        outcome: String,
        /// Approvals still needed after this person's.
        approvalsNeededAfter: u32,
        /// Who else can approve.
        canApprove: Vec<AccountNumber>,
    }

    fn approvals(list: &[auth_multi::tables::Approval]) -> Vec<ApprovalView> {
        list.iter()
            .map(|a| ApprovalView {
                member: a.member,
                when: time(a.when),
            })
            .collect()
    }

    fn rejections(list: &[auth_multi::tables::Rejection]) -> Vec<RejectionView> {
        list.iter()
            .map(|r| RejectionView {
                member: r.member,
                when: time(r.when),
                reason: r.reason.clone(),
            })
            .collect()
    }

    /// What a proposal's one action does at another account of this
    /// service: (that account, the proposal it approves, the actions it
    /// proposes there).
    fn inner(proposal: &Proposal) -> Option<(AccountNumber, Option<u64>, Vec<Action>)> {
        let [action] = &proposal.actions[..] else {
            return None;
        };
        if action.service != auth_multi::SERVICE {
            return None;
        }
        if action.method == MethodNumber::from("approve") {
            let args =
                psio::from_pssz::<auth_multi::action_structs::approve>(&action.rawData).ok()?;
            let outer = read::proposal(args.id)?;
            Some((outer.account, Some(outer.id), Vec::new()))
        } else if action.method == MethodNumber::from("propose") {
            let args =
                psio::from_pssz::<auth_multi::action_structs::propose>(&action.rawData).ok()?;
            Some((args.account, None, args.actions))
        } else {
            None
        }
    }

    /// The accounts a proposal acts for, nearest first.
    fn on_behalf_of(proposal: &Proposal) -> (Vec<AccountNumber>, Option<u64>) {
        let mut chain = Vec::new();
        let Some((account, points_at, mut actions)) = inner(proposal) else {
            return (chain, None);
        };
        chain.push(account);
        // A proposal to propose to propose: follow the stored actions.
        while chain.len() < MAX_DEPTH {
            let [action] = &actions[..] else { break };
            if action.service != auth_multi::SERVICE
                || action.method != MethodNumber::from("propose")
            {
                break;
            }
            let Ok(args) = psio::from_pssz::<auth_multi::action_structs::propose>(&action.rawData)
            else {
                break;
            };
            chain.push(args.account);
            actions = args.actions;
        }
        (chain, points_at)
    }

    /// The steps of a proposal: each member account that is deciding
    /// (it has an open proposal of its own to approve this one), then
    /// this account.
    fn steps(set: &MemberSet, proposal: &Proposal, now: u32) -> Vec<StepView> {
        let mut steps = Vec::new();
        for member in set.approvers() {
            let Some(record) = read::controlling(member) else {
                continue;
            };
            let member_set = read::set_of(&record);
            for theirs in read::proposals_of(member) {
                if now >= theirs.expires {
                    continue;
                }
                if matches!(inner(&theirs), Some((_, Some(id), _)) if id == proposal.id) {
                    steps.push(StepView {
                        account: member,
                        have: member_set.approvals_of(&theirs) as u32,
                        needed: member_set.needed_for(&theirs) as u32,
                        proposal: Some(theirs.id),
                    });
                    break;
                }
            }
        }
        steps.push(StepView {
            account: proposal.account,
            have: set.approvals_of(proposal) as u32,
            needed: set.needed_for(proposal) as u32,
            proposal: Some(proposal.id),
        });
        steps
    }

    fn proposal_view(proposal: &Proposal, now: u32) -> ProposalView {
        let set = read::controlling(proposal.account)
            .map(|record| read::set_of(&record))
            .unwrap_or(MemberSet {
                members: Vec::new(),
                needed: 1,
                control: 1,
            });
        let (onBehalfOf, pointsAt) = on_behalf_of(proposal);
        let (have, needed) = (set.approvals_of(proposal), set.needed_for(proposal));
        ProposalView {
            id: proposal.id,
            account: proposal.account,
            sentAs: onBehalfOf.last().copied().unwrap_or(proposal.account),
            onBehalfOf,
            pointsAt,
            proposer: proposal.proposer,
            reason: proposal.reason.clone(),
            proposed: time(proposal.proposed),
            expires: time(proposal.expires),
            expired: now >= proposal.expires,
            control: proposal.control,
            approved: approvals(&proposal.approvals),
            rejected: rejections(&proposal.rejections),
            canStillApprove: set.can_still_approve(proposal),
            approvalsNeeded: needed as u32,
            approvals: have as u32,
            complete: have >= needed && now < proposal.expires,
            steps: steps(&set, proposal, now),
            actions: proposal
                .actions
                .iter()
                .map(|action| ActionView {
                    sender: action.sender,
                    service: action.service,
                    method: action.method.to_string(),
                    rawData: psio::to_hex(&action.rawData),
                })
                .collect(),
        }
    }

    fn closed_view(closed: &Closed) -> ClosedView {
        ClosedView {
            id: closed.id,
            account: closed.account,
            outcome: outcome_word(closed.outcome).to_string(),
            by: (closed.by.value != 0).then_some(closed.by),
            when: time(closed.when),
            proposer: closed.proposer,
            reason: closed.reason.clone(),
            closeReason: closed.closeReason.clone(),
            proposed: time(closed.proposed),
            control: closed.control,
            approved: approvals(&closed.approvals),
            rejected: rejections(&closed.rejections),
            methods: closed
                .methods
                .iter()
                .map(|m| MethodView {
                    service: m.service,
                    method: m.method.to_string(),
                })
                .collect(),
        }
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn signed_in(&self) -> Answer<AccountNumber> {
            self.user.ok_or_else(|| SIGN_IN.to_string())
        }

        fn only(&self, person: AccountNumber) -> Answer<()> {
            if self.signed_in()? != person {
                return Err(ONLY_SELF.into());
            }
            Ok(())
        }

        /// The record and members of `account`, for one of its members
        /// or the account itself.
        fn as_member(&self, account: AccountNumber) -> Answer<(Record, MemberSet, u8)> {
            let user = self.user.ok_or_else(|| NOT_MEMBER.to_string())?;
            let record = read::controlling(account).ok_or_else(|| NOT_MEMBER.to_string())?;
            let set = read::set_of(&record);
            let level = set.level_of(user);
            if level == NONE && user != account {
                return Err(NOT_MEMBER.into());
            }
            Ok((record, set, level))
        }

        /// The accounts under this service that `person` is told to be
        /// a member of (the registry's rows, while they are true).
        fn accounts_of(person: AccountNumber) -> Vec<AccountNumber> {
            RoleTable::with_service(roles::SERVICE)
                .get_index_pk()
                .range(
                    (person, AccountNumber::MIN, AccountNumber::MIN)
                        ..=(person, AccountNumber::MAX, AccountNumber::MAX),
                )
                .take(roles::MAX_SET)
                .filter(|row| row.authService == auth_multi::SERVICE)
                .map(|row| row.account)
                .filter(|account| read::in_force(*account))
                .collect()
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// The level at which `person` may act as `role`: `none`,
        /// `view`, `propose` or `approve`. Anyone is at least a viewer
        /// of a public account.
        fn mayAct(&self, role: AccountNumber, person: AccountNumber) -> Answer<String> {
            let user = self.signed_in()?;
            let record = read::controlling(role);
            let set = record.as_ref().map(read::set_of);
            let asker_is_member = set.as_ref().is_some_and(|s| s.level_of(user) != NONE);
            if user != person && user != role && !asker_is_member {
                return Err(ONLY_SELF.into());
            }
            let level = set.as_ref().map_or(NONE, |s| s.level_of(person));
            let public = record.is_some_and(|r| r.public);
            Ok(level_word(if level == NONE && public { VIEW } else { level }).to_string())
        }

        /// Who controls `account`.
        fn record(&self, account: AccountNumber) -> Answer<RecordView> {
            let record = read::controlling(account).ok_or_else(|| NOT_MEMBER.to_string())?;
            let set = read::set_of(&record);
            let level = self.user.map_or(NONE, |user| set.level_of(user));
            let member = level != NONE || self.user == Some(account);
            if !member && !record.public {
                return Err(NOT_MEMBER.into());
            }
            Ok(RecordView {
                account,
                status: "ok".into(),
                members: if member {
                    set.members
                        .iter()
                        .map(|m| MemberView {
                            account: m.account,
                            keyService: m.key.as_ref().map(|k| k.service),
                            key: m.key.as_ref().map(|k| psio::to_hex(&k.rawData)),
                            level: level_word(m.level).to_string(),
                            label: m.label.clone(),
                        })
                        .collect()
                } else {
                    Vec::new()
                },
                membersHidden: !member,
                definedBy: record.definer,
                approvalsNeeded: set.needed as u32,
                approvers: set.members.iter().filter(|m| m.level == APPROVE).count() as u32,
                public: record.public,
                controlNeeded: set.control as u32,
                lifetime: record.lifetime,
                changes: record.changes,
                changed: time(record.changed),
                yourLevel: level_word(if level == NONE && record.public {
                    VIEW
                } else {
                    level
                })
                .to_string(),
            })
        }

        /// The open proposals `person` can approve, across accounts:
        /// not expired, and not approved by it yet.
        fn awaiting(&self, person: AccountNumber) -> Answer<Vec<ProposalView>> {
            self.only(person)?;
            let now = now();
            Ok(Self::accounts_of(person)
                .into_iter()
                .flat_map(|account| read::waiting(person, account, now))
                .map(|proposal| proposal_view(&proposal, now))
                .collect())
        }

        /// How many proposals of `role` wait for `person`.
        fn waitingCount(&self, person: AccountNumber, role: AccountNumber) -> Answer<u32> {
            self.only(person)?;
            Ok(read::waiting_count(person, role, now()))
        }

        /// The open proposals of `account`, expired ones included until
        /// they are swept (`expired`).
        fn proposalsOf(&self, account: AccountNumber) -> Answer<Vec<ProposalView>> {
            self.as_member(account)?;
            let now = now();
            Ok(read::proposals_of(account)
                .iter()
                .map(|proposal| proposal_view(proposal, now))
                .collect())
        }

        /// One open proposal, for a member of its account.
        fn proposal(&self, id: u64) -> Answer<ProposalView> {
            let proposal = read::proposal(id).ok_or_else(|| NOT_MEMBER.to_string())?;
            self.as_member(proposal.account)?;
            Ok(proposal_view(&proposal, now()))
        }

        /// The open proposals `person` made, across accounts.
        fn proposedBy(&self, person: AccountNumber) -> Answer<Vec<ProposalView>> {
            self.only(person)?;
            let now = now();
            Ok(
                auth_multi::tables::ProposalTable::with_service(auth_multi::SERVICE)
                    .get_index_by_proposer()
                    .range((person, 0)..=(person, u64::MAX))
                    .take(256)
                    .map(|proposal| proposal_view(&proposal, now))
                    .collect(),
            )
        }

        /// How the proposals of `account` ended, newest first: the last
        /// `auth_multi::MAX_CLOSED` that were sent, rejected, withdrawn
        /// or swept after expiring, and before them those that have
        /// expired and are not swept yet.
        fn history(&self, account: AccountNumber) -> Answer<Vec<ClosedView>> {
            self.as_member(account)?;
            let now = now();
            let mut list: Vec<ClosedView> = read::proposals_of(account)
                .iter()
                .filter(|proposal| now >= proposal.expires)
                .map(|proposal| ClosedView {
                    id: proposal.id,
                    account,
                    outcome: outcome_word(auth_multi::EXPIRED).to_string(),
                    by: None,
                    when: time(proposal.expires),
                    proposer: proposal.proposer,
                    reason: proposal.reason.clone(),
                    closeReason: String::new(),
                    proposed: time(proposal.proposed),
                    control: proposal.control,
                    approved: approvals(&proposal.approvals),
                    rejected: rejections(&proposal.rejections),
                    methods: proposal
                        .actions
                        .iter()
                        .map(|a| MethodView {
                            service: a.service,
                            method: a.method.to_string(),
                        })
                        .collect(),
                })
                .collect();
            list.extend(read::closed_of(account).iter().map(closed_view));
            list.sort_by(|a, b| b.id.cmp(&a.id));
            Ok(list)
        }

        /// What a send by `person` as `account` would be.
        fn sendOutcome(
            &self,
            account: AccountNumber,
            person: AccountNumber,
        ) -> Answer<SendOutcome> {
            self.only(person)?;
            let (_, set, level) = self.as_member(account)?;
            let needed = set.needed as u32;
            let others: Vec<AccountNumber> = set
                .approvers()
                .into_iter()
                .filter(|m| *m != person)
                .collect();
            let (outcome, after) = match level {
                APPROVE if needed <= 1 => ("approve-and-send", 0),
                APPROVE => ("propose-and-approve", needed - 1),
                PROPOSE => ("propose", needed),
                _ => ("refused", needed),
            };
            Ok(SendOutcome {
                outcome: outcome.into(),
                approvalsNeededAfter: after,
                canApprove: others,
            })
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        serve_pql(&request, &Query { user })
    }
}
