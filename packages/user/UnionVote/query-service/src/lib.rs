//! `union-vote+1`: what Union Vote's pages read.
//!
//! One schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`), and the service's site (its pages
//! and its plugin), kept in Files.
//!
//! WHO IS ANSWERED: anybody. A union's members, the votes they hold and
//! its motions are the union's public record (a demonstration service:
//! a union that wanted them private would say so here).
//!
//! A motion is counted by the union AS IT IS NOW, the same as the
//! service counts it: for a motion that ended, the numbers are what its
//! votes would weigh today.
//!
//! States are words (`open`, `executed`, `expired`, `withdrawn`); levels
//! too (`none`, `approve`: every member may vote, nobody else may do
//! anything). An action's arguments are hex text, as in every answer of
//! the chain.
#![allow(non_snake_case)]

#[psibase::service(name = "union-vote+1")]
mod service {
    use psibase::services::{http_server, transact};
    use psibase::*;
    use union_vote::tables::{Motion, Union};
    use union_vote::{read, state_word, tally, EXECUTED, OPEN};

    type Answer<T> = Result<T, String>;

    /// The most unions of one member that `awaiting` looks through.
    const MAX_UNIONS: usize = 32;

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

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MemberView {
        account: AccountNumber,
        votes: u32,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct UnionView {
        account: AccountNumber,
        members: Vec<MemberView>,
        /// All the union's votes, and the fewest yes votes that pass a
        /// motion (more than half of all).
        totalVotes: u64,
        needed: u64,
        /// How long a motion is open for voting, in seconds.
        period: u32,
        /// Whether the account is under this service now. (A union may
        /// be set before the account selects the service.)
        governed: bool,
        /// How many times the union was set, and when last.
        changes: u32,
        changed: TimePointSec,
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
    struct VoteView {
        member: AccountNumber,
        yes: bool,
        /// What the member holds now: what this vote weighs (0: no
        /// longer a member).
        votes: u32,
        when: TimePointSec,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MotionView {
        id: u64,
        account: AccountNumber,
        proposer: AccountNumber,
        title: String,
        actions: Vec<ActionView>,
        opened: TimePointSec,
        closes: TimePointSec,
        /// Who voted, in the order they did.
        votes: Vec<VoteView>,
        /// The members who have not voted, with what they hold.
        notVoted: Vec<MemberView>,
        /// Votes held by those who said yes, and no; all the union's
        /// votes; the fewest yes votes that pass.
        yes: u64,
        no: u64,
        total: u64,
        needed: u64,
        /// More than half of all votes said yes (or it was carried out).
        passed: bool,
        /// Even with every vote still out it would not pass.
        cannotPass: bool,
        executed: bool,
        /// It can no longer be voted on or carried out.
        closed: bool,
        /// `open`, `executed`, `expired` or `withdrawn`.
        state: String,
        /// When it ended, if it was closed.
        ended: Option<TimePointSec>,
        /// Seconds of the voting period left (0: none).
        secondsLeft: u32,
    }

    fn union_view(union: &Union) -> UnionView {
        let total: u64 = union.members.iter().map(|m| m.votes as u64).sum();
        UnionView {
            account: union.account,
            members: union
                .members
                .iter()
                .map(|m| MemberView {
                    account: m.account,
                    votes: m.votes,
                })
                .collect(),
            totalVotes: total,
            needed: total / 2 + 1,
            period: union.period,
            governed: read::in_force(union.account),
            changes: union.changes,
            changed: time(union.changed),
        }
    }

    fn motion_view(union: &Union, motion: &Motion, now: u32) -> MotionView {
        let count = tally(union, motion);
        let over = motion.state == OPEN && now >= motion.closes;
        MotionView {
            id: motion.id,
            account: motion.account,
            proposer: motion.proposer,
            title: motion.title.clone(),
            actions: motion
                .actions
                .iter()
                .map(|a| ActionView {
                    sender: a.sender,
                    service: a.service,
                    method: a.method.to_string(),
                    rawData: psio::hex::to_hex_lower(&a.rawData),
                })
                .collect(),
            opened: time(motion.opened),
            closes: time(motion.closes),
            votes: motion
                .votes
                .iter()
                .map(|v| VoteView {
                    member: v.member,
                    yes: v.yes,
                    votes: union.votes_of(v.member).unwrap_or(0),
                    when: time(v.when),
                })
                .collect(),
            notVoted: union
                .members
                .iter()
                .filter(|m| !motion.votes.iter().any(|v| v.member == m.account))
                .map(|m| MemberView {
                    account: m.account,
                    votes: m.votes,
                })
                .collect(),
            yes: count.yes,
            no: count.no,
            total: count.total,
            needed: count.needed(),
            passed: motion.state == EXECUTED || count.passed(),
            cannotPass: count.cannot_pass(),
            executed: motion.state == EXECUTED,
            closed: motion.state != OPEN || over,
            state: if over {
                "expired".to_string()
            } else {
                state_word(motion.state).to_string()
            },
            ended: (motion.state != OPEN).then(|| time(motion.ended)),
            secondsLeft: if motion.state == OPEN {
                motion.closes.saturating_sub(now)
            } else {
                0
            },
        }
    }

    /// One motion in which an account is, or was, sending an action.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct WorkingOn {
        motion: u64,
        /// `deciding`, `sent` or `declined`.
        state: String,
    }

    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Working {
        /// `none`, `deciding`, `sent` or `declined`: the first of
        /// deciding, sent, declined that some motion is in.
        state: String,
        /// One line, in this service's words.
        line: String,
        /// The same in at most 60 characters ("Vote open: 32 of 60 yes").
        headline: String,
        /// The motion the state is of: the open one, else the last.
        motion: Option<u64>,
        motions: Vec<WorkingOn>,
    }

    struct Query;

    #[psio::graphql_object]
    impl Query {
        /// The union of `account`: its members, the votes they hold, the
        /// voting period. None: the account has no union here.
        fn union(&self, account: AccountNumber) -> Option<UnionView> {
            read::union(account).map(|union| union_view(&union))
        }

        /// One motion, counted as the union is now.
        fn motion(&self, id: u64) -> Option<MotionView> {
            let motion = read::motion(id)?;
            let union = read::union(motion.account)?;
            Some(motion_view(&union, &motion, now()))
        }

        /// The motions kept for `account`, the newest first: every open
        /// one, and the last that ended.
        fn motionsOf(&self, account: AccountNumber) -> Vec<MotionView> {
            let Some(union) = read::union(account) else {
                return Vec::new();
            };
            let now = now();
            let mut list: Vec<MotionView> = read::motions_of(account)
                .iter()
                .map(|motion| motion_view(&union, motion, now))
                .collect();
            list.reverse();
            list
        }

        /// The motions that wait for `member`'s vote: open, within their
        /// voting period, in a union that lists `member`, and not voted
        /// on by it. The newest first. (`member` is a person or any
        /// other account.)
        fn awaiting(&self, member: AccountNumber) -> Vec<MotionView> {
            let now = now();
            let mut list = Vec::new();
            for account in read::unions_of(member, MAX_UNIONS) {
                let Some(union) = read::governing(account) else {
                    continue;
                };
                for motion in read::motions_of(account) {
                    if motion.is_open(now) && !motion.votes.iter().any(|v| v.member == member) {
                        list.push(motion_view(&union, &motion, now));
                    }
                }
            }
            list.sort_by(|a, b| b.id.cmp(&a.id));
            list
        }

        /// The unions that list `member` and are governed by this
        /// service now.
        fn unionsOf(&self, member: AccountNumber) -> Vec<UnionView> {
            read::unions_of(member, MAX_UNIONS)
                .into_iter()
                .filter_map(read::governing)
                .map(|union| union_view(&union))
                .collect()
        }

        /// The level at which `person` may act as `account`: `approve`
        /// for a member (it may open motions and vote), `none` for
        /// anybody else.
        fn level(&self, account: AccountNumber, person: AccountNumber) -> String {
            match read::governing(account).and_then(|union| union.votes_of(person)) {
                Some(_) => "approve".to_string(),
                None => "none".to_string(),
            }
        }

        /// Whether `account`, a union, is working on sending exactly
        /// this action: `hash` is `union_vote::action_hash` of it, 64
        /// hex digits (SHA-256 of the service, 8 bytes least significant
        /// first; the method, the same; the packed arguments).
        ///
        /// `deciding`: an open motion holds it. `sent`: a motion that
        /// was carried out held it. `declined`: a motion that held it
        /// expired or was withdrawn. What "sent" and "declined" look
        /// back on is bounded: the last motions kept for the union.
        fn working(&self, account: AccountNumber, hash: String) -> Answer<Working> {
            let hash: [u8; 32] =
                psio::from_hex_array(&hash).map_err(|_| "hash: 64 hex digits".to_string())?;
            let now = now();
            let union = read::governing(account);
            let mut motions = Vec::new();
            let mut deciding = None;
            if let Some(union) = &union {
                for motion in read::motions_of(account) {
                    if !motion.holds(&hash) {
                        continue;
                    }
                    let state = if motion.is_open(now) {
                        deciding.get_or_insert_with(|| (tally(union, &motion), motion.closes));
                        "deciding"
                    } else if motion.state == EXECUTED {
                        "sent"
                    } else {
                        "declined"
                    };
                    motions.push(WorkingOn {
                        motion: motion.id,
                        state: state.to_string(),
                    });
                }
            }
            let has = |state: &str| motions.iter().any(|m| m.state == state);
            let state = ["deciding", "sent", "declined"]
                .into_iter()
                .find(|state| has(state))
                .unwrap_or("none")
                .to_string();
            let line = match (state.as_str(), deciding) {
                ("deciding", Some((count, _))) if count.passed() => {
                    format!(
                        "{account} voted yes: the motion has passed and waits to be carried out."
                    )
                }
                ("deciding", Some((count, _))) => format!(
                    "{account} is voting: {} of {} votes say yes, {} are needed.",
                    count.yes,
                    count.total,
                    count.needed()
                ),
                ("sent", _) => format!("{account} voted yes and sent this."),
                ("declined", _) => format!("{account} did not pass this before its vote closed."),
                _ => format!("{account} has no motion about this."),
            };
            let headline = match (state.as_str(), deciding) {
                ("deciding", Some((count, _))) if count.passed() => {
                    format!("Passed: {} of {} votes yes", count.yes, count.total)
                }
                ("deciding", Some((count, _))) => format!(
                    "Vote open: {} of {} yes, {} to pass",
                    count.yes,
                    count.total,
                    count.needed()
                ),
                ("sent", _) => "Passed and sent".to_string(),
                ("declined", _) => "Did not pass before the vote closed".to_string(),
                _ => "No motion about this".to_string(),
            };
            let motion = motions
                .iter()
                .rev()
                .find(|m| m.state == state)
                .map(|m| m.motion);
            Ok(Working {
                state,
                line,
                headline,
                motion,
                motions,
            })
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        serve_pql(&request, &Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}
