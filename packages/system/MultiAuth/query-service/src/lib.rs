//! `auth-multi+1`: what the pages of a shared account read
//! (gofractally/psibase#2536).
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`).
//!
//! WHO IS ANSWERED (default deny; a refusal is the field's error):
//!
//! - `mayAct(role, person)`: the person about itself; a member of the
//!   role, and the role, about anybody.
//! - `record(account)`: a member of the account (any level) and the
//!   account, in full. Where the account is public anybody is answered,
//!   WITHOUT the member list (`membersHidden`).
//! - `proposalsOf`, `readyOf`, `proposal`, `history`: a member of the account (any
//!   level: a viewer sees what the account sees) and the account.
//! - `standing(account)`, `proposalStanding(id)`: anybody, and never
//!   refused: how whoever asks stands to the account, as one word.
//!
//! - `awaiting`, `proposedBy`, `waitingCount`, `readyCount`,
//!   `sendOutcome`, `sharedOf`, `invitesTo`: the person about itself.
//!   (`invitesTo` says the members of an account to a person who is
//!   invited to it and is no member yet: who they would join.)
//!
//! - `working(account, hash)`: anybody who is signed
//!   in. The asker already knows the exact action; it is told a state
//!   and one line, never a number or a name.
//!
//! A READ OF AN ACCOUNT IS REFUSED IN THREE STATES, AND EACH IS SAID AS
//! WHAT IT IS (`auth_multi_core::Standing`): nobody is signed in; the
//! service has no record of the account; whoever asks is not one of its
//! people. Each has its own sentence. They were one sentence, and a reader
//! that went by it told a member whose session had not been sent "this is
//! not shown to you" and nothing more. A READER IS NOT TO GO BY THE
//! SENTENCES: `standing` answers the state as a value, which a run that
//! failed cannot give, whatever its words are.
//!
//! WHAT IS STILL NOT TOLD. Whoever is not signed in is told that and
//! nothing else: no standing and no refusal says which accounts have a
//! record (a public record is answered to anybody). And nobody is told
//! whether a proposal they are not shown exists: `proposal(id)` refuses one
//! that is not open in the words for one whose account the asker is no
//! member of, and `proposalStanding` has one word for both.
//!
//! WHAT THAT DOES NOT HIDE (by reading, not measured). No ANSWER tells
//! those two things; what is done before the answer can. For an open
//! proposal, and for an account that has a record, the record is read
//! and, where it names a definer, that is called before whoever asks is
//! refused (`seen`): a definer that aborts, or the time taken, can show
//! somebody who is not shown a proposal that its id is open, and somebody
//! who is not signed in that an account has a record. Said at
//! `proposalStanding` and at `record`.
//!
//! ONE ACCOUNT, ONE SERVICE. Everything here is what `auth-multi` itself
//! holds. A proposal's `onBehalfOf`, `pointsAt` and `steps` are filled
//! only where the other account is under this service too; where an
//! action goes to another auth service they are empty and the steps are
//! this account's own. The picture across services is composed by the
//! client, from each service's own answers: `working` is this
//! service's.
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

    use auth_multi_core::{Standing, NOT_MEMBER, NO_RECORD, NO_SESSION};

    const SIGN_IN: &str = "not authorized: sign in to be answered about yourself";
    const ONLY_SELF: &str = "not authorized: a person is answered about itself";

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

    /// One member: an account, or a key (its checker and the public key
    /// as hex text).
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MemberView {
        account: Option<AccountNumber>,
        /// A key's checker: the id of the code that checks its signatures,
        /// as its 8 bytes (the 8 bytes a claim for the key names). Null
        /// for an account. It is bytes and never an account: an id is no
        /// account's number, and the code it names may be code that no
        /// account holds any more.
        checker: Option<Vec<u8>>,
        key: Option<String>,
        /// `view`, `propose` or `approve`.
        level: String,
        label: String,
    }

    /// Who controls an account.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct RecordView {
        account: AccountNumber,
        /// `ok`.
        // (Paused and frozen are `auth-sig`'s, not built here.)
        status: String,
        /// Empty when hidden from the asker (`membersHidden`).
        members: Vec<MemberView>,
        membersHidden: bool,
        /// Who is invited and has not accepted: no members. Empty when
        /// hidden from the asker.
        invited: Vec<SharedInvite>,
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

    /// A member that is an account: 1 view, 2 propose, 3 approve.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SharedMember {
        account: AccountNumber,
        level: u32,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SharedMethod {
        service: AccountNumber,
        method: String,
    }

    /// An open proposal as it is recorded (`sharedOf`).
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SharedProposal {
        id: u64,
        proposer: AccountNumber,
        reason: String,
        /// Block time, seconds: from then it can no longer be approved.
        expires: u32,
        control: bool,
        /// Who approved, as recorded, in order.
        approved: Vec<AccountNumber>,
        rejected: Vec<AccountNumber>,
        methods: Vec<SharedMethod>,
    }

    /// An invite of an account that is not accepted yet
    /// (`sharedOf`, `record`): the person is no member.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SharedInvite {
        person: AccountNumber,
        /// 1 view, 2 propose, 3 approve.
        level: u32,
        by: AccountNumber,
    }

    /// Invites to the person (`invitesTo`).
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct InviteView {
        account: AccountNumber,
        by: AccountNumber,
        /// 1 view, 2 propose, 3 approve.
        level: u32,
        /// The members that have accepted, each once.
        members: Vec<SharedMember>,
        /// The approvals a send needs now.
        needed: u32,
        /// The approvals it was asked to need once enough have accepted.
        wanted: u32,
    }

    /// An account the person is a member of (`sharedOf`).
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SharedView {
        account: AccountNumber,
        members: Vec<SharedMember>,
        keys: u32,
        needed: u32,
        control: u32,
        public: bool,
        proposals: Vec<SharedProposal>,
        /// Invites made and not accepted yet.
        invites: Vec<SharedInvite>,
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
        /// That proposal is still open. When it is not (sent, rejected,
        /// withdrawn or swept), this one can no longer be sent: its
        /// send is refused, and it stays until it expires or is
        /// withdrawn.
        pointsAtOpen: bool,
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
        /// The approvals needed are there: it can be sent (by the
        /// account, or by a member who may propose or approve and pays
        /// for the send).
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

    /// One proposal that holds an action.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct WorkingOn {
        proposal: u64,
        /// `deciding`, `sent` or `declined`.
        state: String,
    }

    /// Whether an account is working on sending one exact action.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Working {
        /// `none`, `deciding`, `sent` or `declined`: deciding if any
        /// proposal that holds the action is open; otherwise sent if
        /// one of them was sent; otherwise declined.
        state: String,
        /// One sentence, in this service's words. No counts, no names
        /// but the account's.
        line: String,
        /// Every proposal of the account that holds the action, open or
        /// among the closed ones still kept, oldest first.
        proposals: Vec<WorkingOn>,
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
    /// service.
    enum Inner {
        /// It approves that proposal, of that account if it is still open.
        Approves(u64, Option<AccountNumber>),
        /// It proposes these actions at that account.
        Proposes(AccountNumber, Vec<Action>),
    }

    fn inner(proposal: &Proposal) -> Option<Inner> {
        let [action] = &proposal.actions[..] else {
            return None;
        };
        if action.service != auth_multi::SERVICE {
            return None;
        }
        if action.method == MethodNumber::from("approve") {
            let args =
                psio::from_pssz::<auth_multi::action_structs::approve>(&action.rawData).ok()?;
            Some(Inner::Approves(
                args.id,
                read::proposal(args.id).map(|outer| outer.account),
            ))
        } else if action.method == MethodNumber::from("propose") {
            let args =
                psio::from_pssz::<auth_multi::action_structs::propose>(&action.rawData).ok()?;
            Some(Inner::Proposes(args.account, args.actions))
        } else {
            None
        }
    }

    /// The accounts a proposal acts for, nearest first; the proposal it
    /// would approve; and whether that one is still open.
    fn on_behalf_of(proposal: &Proposal) -> (Vec<AccountNumber>, Option<u64>, bool) {
        let mut chain = Vec::new();
        let mut actions = match inner(proposal) {
            None => return (chain, None, false),
            Some(Inner::Approves(id, account)) => {
                chain.extend(account);
                return (chain, Some(id), account.is_some());
            }
            Some(Inner::Proposes(account, actions)) => {
                chain.push(account);
                actions
            }
        };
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
        (chain, None, false)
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
                if matches!(inner(&theirs), Some(Inner::Approves(id, _)) if id == proposal.id) {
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
        let (onBehalfOf, pointsAt, pointsAtOpen) = on_behalf_of(proposal);
        let (have, needed) = (set.approvals_of(proposal), set.needed_for(proposal));
        ProposalView {
            id: proposal.id,
            account: proposal.account,
            sentAs: onBehalfOf.last().copied().unwrap_or(proposal.account),
            onBehalfOf,
            pointsAt,
            pointsAtOpen,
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

        /// HOW WHOEVER ASKS STANDS TO `account`, with what the service
        /// holds of it where it holds a record: the record, its members
        /// and the asker's level among them. The one place that works a
        /// standing out: `standing`, `record` and everything that is for
        /// an account's people go by it.
        fn seen(&self, account: AccountNumber) -> (Standing, Option<(Record, MemberSet, u8)>) {
            let held = read::controlling(account).map(|record| {
                let set = read::set_of(&record);
                let level = self.user.map_or(NONE, |user| set.level_of(user));
                (record, set, level)
            });
            let standing = Standing::of(
                self.user.is_some(),
                held.as_ref().map(|(record, _, level)| {
                    (record.public, *level != NONE || self.user == Some(account))
                }),
            );
            (standing, held)
        }

        /// The record and members of `account`, for one of its members
        /// or the account itself. Everybody else is refused in the
        /// sentence of their own state (`Standing::people_only`); whoever
        /// is not signed in before anything of the account is read.
        fn as_member(&self, account: AccountNumber) -> Answer<(Record, MemberSet, u8)> {
            if self.user.is_none() {
                return Err(NO_SESSION.into());
            }
            let (standing, held) = self.seen(account);
            standing.people_only()?;
            held.ok_or_else(|| NO_RECORD.to_string())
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

        /// HOW WHOEVER ASKS STANDS TO `account`, as one word:
        /// `no-session` (nobody is signed in: said before anything of the
        /// account is looked at), `no-record` (this service holds no
        /// record of it), `not-member` (it has one, which is not public,
        /// and whoever asks is not one of its people), `public` (it is
        /// public and whoever asks is not one of its people: `record`
        /// answers without them), `member` (one of its people, or the
        /// account: `record` answers in full).
        ///
        /// Never refused. It is how a reader tells WHY `record`, or what
        /// is for an account's people, was refused or came without the
        /// people: by this value, and not by the words of a refusal.
        fn standing(&self, account: AccountNumber) -> Answer<String> {
            let standing = match self.user {
                None => Standing::NoSession,
                Some(_) => self.seen(account).0,
            };
            Ok(standing.word().to_string())
        }

        /// How whoever asks stands to the open proposal `id`: `no-session`,
        /// `member` (one of the people of its account, or the account:
        /// `proposal` answers), or `not-member`, which is said of a
        /// proposal that is not open as well: nobody is told whether a
        /// proposal they are not shown exists. Never refused.
        ///
        /// NOT HIDDEN (by reading, not measured): for an OPEN proposal,
        /// asked about by anybody signed in, the record of its account is
        /// read and, where it names a definer, that is called (`seen`:
        /// `read::controlling`, `read::set_of`, `ask_definer`) before the
        /// word is answered, so a definer that aborts, or the time taken,
        /// can show somebody who is not shown a proposal that its id is
        /// open. (`proposal(id)` reads the same before it refuses.)
        fn proposalStanding(&self, id: u64) -> Answer<String> {
            let standing = match (self.user, read::proposal(id)) {
                (None, _) => Standing::NoSession,
                (Some(_), Some(proposal)) if self.seen(proposal.account).0 == Standing::Member => {
                    Standing::Member
                }
                (Some(_), _) => Standing::NotMember,
            };
            Ok(standing.word().to_string())
        }

        /// Who controls `account`.
        ///
        /// NOT HIDDEN (by reading, not measured): the record is read and,
        /// where it names a definer, that is called (`seen`) BEFORE the
        /// state of whoever asks is looked at, signed in or not (a public
        /// record is answered to anybody), so a definer that aborts, or
        /// the time taken, can show
        /// somebody who is refused here with nobody signed in that the
        /// account has a record. (Whoever is signed in is told that
        /// anyway, by `standing`.) It is the same reading that can show
        /// somebody who is not shown a proposal that its id is open
        /// (`proposalStanding`).
        fn record(&self, account: AccountNumber) -> Answer<RecordView> {
            let (standing, held) = self.seen(account);
            // In full to its people; without them where it is public, to
            // anybody; otherwise refused, in the sentence of the state.
            let member =
                standing.record(held.as_ref().is_some_and(|(record, ..)| record.public))?;
            let (record, set, level) = held.ok_or_else(|| NO_RECORD.to_string())?;
            Ok(RecordView {
                account,
                status: "ok".into(),
                members: if member {
                    set.members
                        .iter()
                        .map(|m| MemberView {
                            account: m.account,
                            checker: m.key.as_ref().map(|k| claimed_code_id(k).to_vec()),
                            key: m.key.as_ref().map(|k| psio::to_hex(&k.rawData)),
                            level: level_word(m.level).to_string(),
                            label: m.label.clone(),
                        })
                        .collect()
                } else {
                    Vec::new()
                },
                membersHidden: !member,
                invited: if member {
                    read::invites_of(account)
                        .into_iter()
                        .map(|invite| SharedInvite {
                            person: invite.person,
                            level: invite.level as u32,
                            by: invite.by,
                        })
                        .collect()
                } else {
                    Vec::new()
                },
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

        /// The open proposals `person` can still approve, across
        /// accounts: not expired, short of the approvals they need, and
        /// not approved by it yet.
        fn awaiting(&self, person: AccountNumber) -> Answer<Vec<ProposalView>> {
            self.only(person)?;
            let now = now();
            Ok(read::accounts_of(person)
                .into_iter()
                .flat_map(|account| read::waiting(person, account, now))
                .map(|proposal| proposal_view(&proposal, now))
                .collect())
        }

        /// How many proposals of `role` wait for `person` to approve:
        /// open, short of the approvals they need, and not approved by
        /// it. (Not those that are approved and only wait to be sent:
        /// `readyCount`.)
        fn waitingCount(&self, person: AccountNumber, role: AccountNumber) -> Answer<u32> {
            self.only(person)?;
            Ok(read::waiting_count(person, role, now()))
        }

        /// How many proposals of `role` have the approvals they need
        /// and only wait to be sent, as `person`, a member of any
        /// level, is told. (The account sends one, or a member who may
        /// propose or approve and pays for it; a member who may only
        /// view is told the number and can send none.)
        fn readyCount(&self, person: AccountNumber, role: AccountNumber) -> Answer<u32> {
            self.only(person)?;
            Ok(read::ready(person, role, now()).len() as u32)
        }

        /// The proposals of `account` that have the approvals they
        /// need and only wait to be sent. For a member of any level.
        fn readyOf(&self, account: AccountNumber) -> Answer<Vec<ProposalView>> {
            self.as_member(account)?;
            let now = now();
            Ok(read::ready(account, account, now)
                .iter()
                .map(|proposal| proposal_view(proposal, now))
                .collect())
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

        /// One open proposal, for a member of its account. Nobody else
        /// is told whether there is one: whoever is not signed in is
        /// refused first, and a proposal that is not open is refused in
        /// the words for one whose account the asker is no member of.
        fn proposal(&self, id: u64) -> Answer<ProposalView> {
            if self.user.is_none() {
                return Err(NO_SESSION.into());
            }
            let proposal = read::proposal(id).ok_or_else(|| NOT_MEMBER.to_string())?;
            self.as_member(proposal.account)
                .map_err(|_| NOT_MEMBER.to_string())?;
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

        /// EVERYTHING THE CLIENT PLUGIN HOLDS FOR `person`, in one answer:
        /// the accounts under this service that the person is a member
        /// of, each with its members that are accounts (once each, with
        /// the level), how many members are keys, the approvals a send
        /// and a change of control need, and its open proposals as they
        /// are recorded (who approved, who rejected, what they send).
        /// It is what the service's UI events keep current afterwards
        /// (`auth_multi_core`): nothing here is worked out from the time
        /// of asking.
        fn sharedOf(&self, person: AccountNumber) -> Answer<Vec<SharedView>> {
            self.only(person)?;
            Ok(read::accounts_of(person)
                .into_iter()
                .filter_map(|account| {
                    let record = read::controlling(account)?;
                    let set = read::set_of(&record);
                    if set.level_of(person) == NONE {
                        return None;
                    }
                    let mut listed = set.accounts();
                    listed.truncate(auth_multi_core::MAX_MEMBERS);
                    Some(SharedView {
                        account,
                        members: listed
                            .into_iter()
                            .map(|(account, level)| SharedMember {
                                account,
                                level: level as u32,
                            })
                            .collect(),
                        keys: set
                            .members
                            .iter()
                            .filter(|m| m.key.is_some())
                            .count()
                            .min(255) as u32,
                        needed: set.needed as u32,
                        control: set.control as u32,
                        public: record.public,
                        invites: read::invites_of(account)
                            .into_iter()
                            .map(|invite| SharedInvite {
                                person: invite.person,
                                level: invite.level as u32,
                                by: invite.by,
                            })
                            .collect(),
                        proposals: read::proposals_of(account)
                            .iter()
                            .map(|proposal| SharedProposal {
                                id: proposal.id,
                                proposer: proposal.proposer,
                                reason: proposal.reason.clone(),
                                expires: proposal.expires,
                                control: proposal.control,
                                approved: proposal.approvals.iter().map(|a| a.member).collect(),
                                rejected: proposal.rejections.iter().map(|r| r.member).collect(),
                                methods: proposal
                                    .actions
                                    .iter()
                                    .map(|action| SharedMethod {
                                        service: action.service,
                                        method: action.method.to_string(),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    })
                })
                .collect())
        }

        /// The invites to `person` and not accepted yet, by
        /// accounts under this service: who invited, at which level, the
        /// members that have accepted and the approvals a send needs.
        /// The first `auth_multi::MAX_INVITES_TO`.
        fn invitesTo(&self, person: AccountNumber) -> Answer<Vec<InviteView>> {
            self.only(person)?;
            Ok(read::invites_to(person)
                .into_iter()
                .filter_map(|invite| {
                    let record = read::controlling(invite.account)?;
                    let set = read::set_of(&record);
                    let mut listed = set.accounts();
                    listed.truncate(auth_multi_core::MAX_INVITE_MEMBERS);
                    Some(InviteView {
                        account: invite.account,
                        by: invite.by,
                        level: invite.level as u32,
                        members: listed
                            .into_iter()
                            .map(|(account, level)| SharedMember {
                                account,
                                level: level as u32,
                            })
                            .collect(),
                        needed: set.needed as u32,
                        wanted: read::wanted(&record).0 as u32,
                    })
                })
                .collect())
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

        /// Whether `account` is working on sending the action whose hash
        /// is `hash`: 64 hex digits of `auth_multi::action_hash`, the
        /// SHA-256 of the service (8 bytes, least significant first),
        /// the method (the same) and the packed arguments.
        ///
        /// What "sent" and "declined" look back on is bounded: the last
        /// `auth_multi::MAX_CLOSED` proposals of the account.
        fn working(&self, account: AccountNumber, hash: String) -> Answer<Working> {
            self.signed_in()?;
            let hash: [u8; 32] =
                psio::from_hex_array(&hash).map_err(|_| "hash: 64 hex digits".to_string())?;
            let now = now();
            let mut proposals = Vec::new();
            for row in read::work(account, hash) {
                let state = match row.state {
                    auth_multi::DECIDING => match read::proposal(row.id) {
                        Some(open) if now < open.expires => "deciding",
                        _ => "declined",
                    },
                    auth_multi::SENT => "sent",
                    _ => "declined",
                };
                proposals.push(WorkingOn {
                    proposal: row.id,
                    state: state.to_string(),
                });
            }
            let has = |state: &str| proposals.iter().any(|p| p.state == state);
            let state = ["deciding", "sent", "declined"]
                .into_iter()
                .find(|state| has(state))
                .unwrap_or("none")
                .to_string();
            let line = match state.as_str() {
                "deciding" => format!("{account} is deciding: its approvers have been asked."),
                "sent" => format!("{account} sent this."),
                "declined" => format!("{account} decided not to send this, or let it run out."),
                _ => format!("{account} has not been asked to send this."),
            };
            Ok(Working {
                state,
                line,
                proposals,
            })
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
