//! The plugin's picture of the signed-in person's shared accounts: what it
//! has read of the chain, kept in its own memory, and the approvals the
//! person gave here that the chain has not yet said. Every answer of a
//! live query is made from it. It is gone with the instance: nothing of it
//! is kept anywhere else, and nothing repairs it.
//!
//! HOW IT IS FILLED. By ONE answer of the query service
//! (`sharedOf(person)`: every account the person is a member of, with its
//! members, its numbers and its open proposals as they are recorded). That
//! query is the query of the plugin's subscription to the service's
//! events, so the answer and the events after it are of one place in the
//! chain: the answer is as of a block, and the events of every later block
//! follow.
//!
//! HOW IT IS KEPT. Each of the service's events is put into it ([`fold`]):
//! a proposal made (whole), an approval, a rejection, a proposal sent,
//! withdrawn or expired, an account's record changed (whole), the person
//! removed from an account, an invite made (to the person, or by an
//! account that is held to somebody else) and an invite ended. Nothing is
//! read for any of them, with one exception: the person became a member of
//! an account of which nothing is held, whose open proposals no event
//! says; then the whole is read once more.
//!
//! WHEN THE EVENTS ARE NOT FOLLOWED (the node has no place for another
//! subscriber, the connection was lost): every answer says so
//! ([`followed`]), and NOTHING IS READ AS TIME PASSES. The plugin
//! subscribes again at once and keeps no pause of its own (the host holds
//! a subscription until the node can be asked); a subscription that ended
//! without having said anything is not asked for again until a view opens
//! a query or the host signs the plugin in.
//!
//! THE CHAIN'S TIME is kept as the subscription's updates say it (a
//! block's own; the host says every block, with events or none): the
//! latest one heard ([`heard`]). It serves one thing, what waits for the
//! person ([`waits`]): a proposal that can no longer be approved waits for
//! nobody. No list a view reads is made with it, nothing is read or
//! followed for it, and while the events are not followed none is heard.
//! The device's clock is never read.
//!
//! THE PERSON'S OWN APPROVAL shows at once as `pending` on the proposal;
//! it is dropped when the service's event of it arrives, when the chain
//! says the transaction was applied (the approval is then held as of that
//! block), or when the chain refuses it.
//!
//! THE PERSON'S OWN ANSWER TO AN INVITE (accept, decline) and AN ACCOUNT
//! THEY ARE MAKING show at once in the same way. When the chain applied
//! one, the invite is held no more; having accepted, and having made an
//! account, the whole is read once (the new account's open proposals are
//! in no event), when it is next asked about.
//!
//! ACCOUNTS ARE HELD AS NUMBERS (gofractally/psibase#2608, #2718 item 8).
//! The service says an account as the text of its number in an answer and
//! as the number in an event, and the host says who is signed in by name:
//! for an account whose name is hashed those are different texts of one
//! account (`#...` and the name). So what is held is the number, the
//! person is the member with THEIR number, and a name is written only
//! where an answer is made ([`groups`], [`invites`]: `names::written`,
//! the host's spelling, which whoever words the answer has asked for all
//! its accounts together, `names::worded_now`). Nothing is read from the
//! node for a name.

use crate::api::live::{Group, Invite, Invited, Person, Sends, Waiting, APPROVE, PROPOSE};
use crate::names;
use auth_multi_core::ui::AuthMultiUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, kind, Error, Result, Signal};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// An open proposal as it is recorded. Every account in it is its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Proposal {
    pub id: u64,
    pub proposer: u64,
    pub reason: String,
    pub expires: u32,
    pub control: bool,
    /// In the order they approved.
    pub approved: Vec<u64>,
    pub rejected: Vec<u64>,
    /// (the service, its method), in order.
    pub methods: Vec<(u64, String)>,
}

/// An account the person is a member of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Account {
    /// (the member's number, level), each once, in the record's order.
    pub members: Vec<(u64, u32)>,
    pub keys: u32,
    pub needed: u32,
    pub control: u32,
    pub public: bool,
    /// By number.
    pub proposals: Vec<Proposal>,
    /// Its invites that are not accepted: (person, level, by), by the
    /// person's number.
    pub invites: Vec<(u64, u32, u64)>,
}

/// Invites to the person and not accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviteTo {
    pub by: u64,
    pub level: u32,
    /// (the member's number, level), each once: who has accepted.
    pub members: Vec<(u64, u32)>,
    pub needed: u32,
    pub wanted: u32,
}

/// What the node answers the picture's query with: by the account's number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub accounts: BTreeMap<u64, Account>,
    pub invites: BTreeMap<u64, InviteTo>,
}

/// What the person did here that the chain has not yet said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pending {
    /// Approvals: (handle, proposal).
    approvals: Vec<(u64, u64)>,
    /// Answers to invites: (handle, the account's number, accepted).
    answers: Vec<(u64, u64, bool)>,
    /// Accounts being made: (handle, the name as the person gave it).
    making: Vec<(u64, String)>,
}

impl Proposal {
    /// It can no longer be approved at `time` (the chain's, as heard):
    /// the service takes an approval only before `expires`. Not known
    /// where no time was heard, or where the proposal says no `expires`
    /// (0: the service gives every proposal one).
    fn past(&self, time: Option<u32>) -> bool {
        self.expires != 0 && time.is_some_and(|time| self.expires <= time)
    }
}

impl Account {
    fn approver(&self, account: u64) -> bool {
        self.members
            .iter()
            .any(|(member, level)| *member == account && *level == APPROVE)
    }

    /// Whether `account` may send what has its approvals: the service's
    /// rule for a send a member makes and pays for, a member who may
    /// propose or approve (one who may only view may not).
    fn sender(&self, account: u64) -> bool {
        self.members
            .iter()
            .any(|(member, level)| *member == account && *level >= PROPOSE)
    }

    /// How many approvals `proposal` needs: the account's for a change of
    /// who controls it, or for a send.
    fn needs(&self, proposal: &Proposal) -> u32 {
        if proposal.control {
            self.control
        } else {
            self.needed
        }
    }

    /// IT HAS THE APPROVALS IT NEEDS, as they are held: those of who
    /// approves now, each once (`fold` keeps them so, as the service
    /// does). (The service also counts no two approvals given by the same
    /// one key; which key gave an approval is not held here. The
    /// proposal's own page asks the service.)
    fn ready(&self, proposal: &Proposal) -> bool {
        proposal.approved.len() as u32 >= self.needs(proposal)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    accounts: BTreeMap<u64, Account>,
    invites: BTreeMap<u64, InviteTo>,
    /// The block this is as of.
    block: u32,
    /// The block it was read at: the events of every later block are put
    /// into it, those of this block and before are in it.
    read_at: u32,
}

/// Where the one subscription to the service's events is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Status {
    /// None was asked for.
    #[default]
    Idle,
    /// Asked for, and its events have not begun.
    Starting,
    /// The node sends this plugin the service's events.
    Following,
    /// It ended, and the next one has not begun to be followed.
    Ended,
}

#[derive(Default)]
struct State {
    /// Whose picture this is: the person's number (0: nobody's).
    user: u64,
    held: Option<Held>,
    /// What is held may lack something: it is read before it is answered from.
    stale: bool,
    status: Status,
    /// The task that subscribes is alive.
    running: bool,
    /// A subscription was asked for and has said nothing yet: its answer
    /// is the read that is waited for.
    awaiting_answer: bool,
    /// The node is being asked now.
    reading: bool,
    /// The events that came while the node was being asked: those of a
    /// block after the answer's are put into the answer.
    log: Vec<(u32, Vec<u8>)>,
    pending: Pending,
    next: u64,
    /// THE CHAIN'S TIME AS IT WAS HEARD: the latest a block's update of the
    /// subscription said (`host::Update::time`: the block's own, seconds).
    /// None: no update has said one yet. It is the chain's and nobody's
    /// own, so it stays when another account signs in. Never the device's
    /// clock: nothing here reads one.
    time: Option<u32>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// The node said something that was waited for, or will not.
    static READ: Signal = Signal::new();
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// The signal every live query waits on.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

/// Each open query is evaluated again, and answered again if its answer differs.
pub fn announce() {
    CHANGED.with(Signal::notify_all);
    // (What waits for the person may be another number now: the badge's keeper is handed it.)
    crate::badge::look();
}

/// Whether changes made elsewhere arrive by themselves: false once a
/// subscription has ended and until the next is followed. (Asked for and
/// not yet heard of counts as followed: what is held then is the
/// subscription's own answer or is replaced by it; if it comes to nothing
/// the answer is given again, saying so.)
pub fn followed() -> bool {
    with(|s| matches!(s.status, Status::Starting | Status::Following))
}

/// The block what is held is as of (0: nothing is held).
pub fn as_of() -> u32 {
    with(|s| s.held.as_ref().map_or(0, |held| held.block))
}

/// The picture is `user`'s: another person's is dropped.
fn of_user(s: &mut State, user: u64) {
    if s.user != user {
        s.user = user;
        s.held = None;
        s.stale = false;
        s.pending = Pending::default();
        s.log.clear();
    }
}

/// The person's shared accounts as they are held, with the approvals
/// given here laid over them, and whether any such approval shows.
///
/// EVERY ACCOUNT IS WRITTEN BY ITS NAME (`names::written`), and the list is
/// BY NAME, as the schema says of it: not by number, which is the order
/// of what is held and of the node's tables, nor by the text of a number.
/// `user` is the person's number: what is theirs is found by it.
pub fn groups(user: u64) -> (Vec<Group>, bool) {
    with(|s| {
        let mut any = false;
        let Some(held) = s.held.as_ref().filter(|_| s.user == user) else {
            return (Vec::new(), false);
        };
        let mut groups: Vec<Group> = held
            .accounts
            .iter()
            .map(|(number, account)| Group {
                account: names::written(*number),
                people: account
                    .members
                    .iter()
                    .map(|(member, level)| Person {
                        account: names::written(*member),
                        level: *level,
                    })
                    .collect(),
                keys: account.keys,
                needed: account.needed,
                control: account.control,
                public: account.public,
                waiting: account
                    .proposals
                    .iter()
                    .map(|proposal| {
                        let has = proposal.approved.contains(&user);
                        let needed = account.needs(proposal);
                        let ready = account.ready(proposal);
                        let pending =
                            !has && s.pending.approvals.iter().any(|(_, id)| *id == proposal.id);
                        any |= pending;
                        Waiting {
                            id: proposal.id,
                            proposer: names::written(proposal.proposer),
                            reason: proposal.reason.clone(),
                            expires: proposal.expires,
                            control: proposal.control,
                            approved: proposal
                                .approved
                                .iter()
                                .map(|member| names::written(*member))
                                .collect(),
                            rejected: proposal
                                .rejected
                                .iter()
                                .map(|member| names::written(*member))
                                .collect(),
                            needed,
                            yours: !has && account.approver(user),
                            pending,
                            sends: proposal
                                .methods
                                .iter()
                                .map(|(service, method)| Sends {
                                    service: names::written(*service),
                                    method: method.clone(),
                                })
                                .collect(),
                            ready,
                            sendable: ready && account.sender(user),
                        }
                    })
                    .collect(),
                invited: {
                    let mut invited: Vec<Invited> = account
                        .invites
                        .iter()
                        .map(|(person, level, by)| Invited {
                            account: names::written(*person),
                            level: *level,
                            by: names::written(*by),
                        })
                        .collect();
                    invited.sort_by(|a, b| a.account.cmp(&b.account));
                    invited
                },
            })
            .collect();
        groups.sort_by(|a, b| a.account.cmp(&b.account));
        (groups, any)
    })
}

/// The invites to the person as it is held, with their answers
/// given here laid over it, and whether any such answer shows. Written by
/// name and listed by name, as [`groups`].
pub fn invites(user: u64) -> (Vec<Invite>, bool) {
    with(|s| {
        let mut any = false;
        let Some(held) = s.held.as_ref().filter(|_| s.user == user) else {
            return (Vec::new(), false);
        };
        let mut invites: Vec<Invite> = held
            .invites
            .iter()
            .map(|(account, invite)| {
                let said = |accepted: bool| {
                    s.pending
                        .answers
                        .iter()
                        .any(|(_, of, how)| of == account && *how == accepted)
                };
                let (accepting, declining) = (said(true), said(false));
                any |= accepting | declining;
                Invite {
                    account: names::written(*account),
                    by: names::written(invite.by),
                    level: invite.level,
                    people: invite
                        .members
                        .iter()
                        .map(|(member, level)| Person {
                            account: names::written(*member),
                            level: *level,
                        })
                        .collect(),
                    needed: invite.needed,
                    wanted: invite.wanted,
                    accepting,
                    declining,
                }
            })
            .collect();
        invites.sort_by(|a, b| a.account.cmp(&b.account));
        (invites, any)
    })
}

/// WHAT WAITS FOR THE PERSON'S OWN WORD, as it is held: what the app's
/// badge counts (`crate::badge`). Every account is its number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Waits {
    /// The open proposals that wait for the person's approval: (the
    /// account, the proposal's number, what it would send as (the
    /// service, its method), in order).
    pub proposals: Vec<(u64, u64, Vec<(u64, String)>)>,
    /// The accounts whose invite to the person is not answered.
    pub invites: Vec<u64>,
}

/// Whether anything is held of `user`: their picture was read.
pub fn holds(user: u64) -> bool {
    with(|s| user != 0 && s.user == user && s.held.is_some())
}

/// Whether the picture is ANOTHER person's than `user`: somebody else was
/// signed in before, in this instance, and the events that are followed
/// are theirs.
pub fn anothers(user: u64) -> bool {
    with(|s| s.user != 0 && s.user != user)
}

/// What waits for `user` (their number) in what is held; none: nothing is
/// held of them ([`holds`]).
///
/// A PROPOSAL WAITS FOR THE PERSON while they may approve it (an Approve
/// member of its account), it is short of the approvals it needs, and they
/// have said nothing to it: it does so no more once the chain says they
/// approved or rejected it, or that it is gone (sent, withdrawn, expired,
/// rejected for good). One that has its approvals waits to be SENT, which
/// anybody of the account who may can do: it is nobody's own.
/// AN INVITE WAITS from when it is made until the chain says it ended
/// (accepted, declined, withdrawn).
///
/// AS THE CHAIN SAID IT: what the person did here that the chain has not
/// yet said (`Pending`) changes nothing of this.
///
/// A PROPOSAL THAT CAN NO LONGER BE APPROVED WAITS FOR NOBODY: one whose
/// `expires` is at or before the chain's time as it was heard
/// ([`heard`]) is left out, as the service refuses an approval from that
/// time on. The service says "expired" only when somebody has it close
/// such proposals, so the event is not waited for. Until a time is heard
/// nothing can be told to have expired: the proposal is counted, and
/// leaves at the first time heard that is not before its `expires`. No
/// clock is read. (The lists a view reads, [`groups`], are not made by
/// this rule: they say every open proposal with its `expires`.)
pub fn waits(user: u64) -> Option<Waits> {
    with(|s| {
        let (held, waiting) = waiting(s, user)?;
        Some(Waits {
            proposals: waiting
                .into_iter()
                .map(|(account, proposal)| (account, proposal.id, proposal.methods.clone()))
                .collect(),
            invites: held.invites.keys().copied().collect(),
        })
    })
}

/// What is held of `user`, and the proposals in it that wait for them,
/// each with its account's number: the rule of [`waits`]. (Nothing is
/// copied: a block's time asks this, [`heard`].)
fn waiting(s: &State, user: u64) -> Option<(&Held, Vec<(u64, &Proposal)>)> {
    let held = s.held.as_ref().filter(|_| user != 0 && s.user == user)?;
    let mut waiting = Vec::new();
    for (number, account) in &held.accounts {
        if !account.approver(user) {
            continue;
        }
        for proposal in &account.proposals {
            if account.ready(proposal)
                || proposal.approved.contains(&user)
                || proposal.rejected.contains(&user)
                || proposal.past(s.time)
            {
                continue;
            }
            waiting.push((*number, proposal));
        }
    }
    Some((held, waiting))
}

/// THE CHAIN'S TIME WAS HEARD: `time`, a block's own, as an update of the
/// subscription said it. The latest one heard is kept (a block of another
/// fork that is earlier puts nothing back). Whether FEWER PROPOSALS WAIT
/// for `user` by it: the badge is then looked at again.
fn heard(time: u32, user: u64) -> bool {
    with(|s| {
        if s.time.is_some_and(|latest| latest >= time) {
            return false;
        }
        let count = |s: &State| waiting(s, user).map_or(0, |(_, waiting)| waiting.len());
        let before = count(s);
        s.time = Some(time);
        count(s) != before
    })
}

/// The accounts the person is making here that the chain has not yet said.
pub fn creating(user: u64) -> Vec<String> {
    with(|s| {
        if s.user != user {
            return Vec::new();
        }
        s.pending
            .making
            .iter()
            .map(|(_, name)| name.clone())
            .collect()
    })
}

// ------------------------------------------------ the person's own approval

/// The person approves `id` now: it shows at once, as not yet confirmed.
/// The handle is given to [`confirm`] or [`drop_pending`].
pub fn begin_approve(id: u64) -> u64 {
    let handle = with(|s| {
        s.next += 1;
        s.pending.approvals.push((s.next, id));
        s.next
    });
    announce();
    handle
}

/// The chain refused it (or it never got there): what it was about shows as it is held.
pub fn drop_pending(handle: u64) {
    with(|s| {
        s.pending.approvals.retain(|(held, _)| *held != handle);
        s.pending.answers.retain(|(held, _, _)| *held != handle);
        s.pending.making.retain(|(held, _)| *held != handle);
    });
    announce();
}

/// The person answers the invite of `account` (its number) now
/// (`accepted`, or declined): it shows at once, as not yet confirmed. The
/// handle is given to [`confirm_answer`] or [`drop_pending`].
pub fn begin_answer(account: u64, accepted: bool) -> u64 {
    let handle = with(|s| {
        s.next += 1;
        s.pending.answers.push((s.next, account, accepted));
        s.next
    });
    announce();
    handle
}

/// The chain applied the person's answer, in `block`: the invite is held
/// no more. Having accepted, the person is a member of an account of
/// which nothing is held: the whole is read when it is next asked about.
/// (If the service's event of it came first, this changes nothing.)
pub fn confirm_answer(handle: u64, account: u64, accepted: bool, user: u64, block: Option<u32>) {
    with(|s| {
        let before = s.pending.answers.len();
        s.pending.answers.retain(|(held, _, _)| *held != handle);
        if s.pending.answers.len() == before {
            return;
        }
        let Some(held) = s.held.as_mut().filter(|_| s.user == user) else {
            return;
        };
        if block.is_some_and(|block| block <= held.read_at) {
            return;
        }
        if held.invites.remove(&account).is_some() {
            held.block = held.block.max(block.unwrap_or(0));
        }
        s.stale |= accepted;
    });
    announce();
}

/// The person makes the account `name` now: it shows at once, as not yet
/// said by the chain. The handle is given to [`confirm_making`] or
/// [`drop_pending`].
pub fn begin_making(name: &str) -> u64 {
    let handle = with(|s| {
        s.next += 1;
        s.pending.making.push((s.next, name.to_string()));
        s.next
    });
    announce();
    handle
}

/// The chain applied it: the person is a member of an account of which
/// nothing may be held yet, so the whole is read when it is next asked
/// about.
pub fn confirm_making(handle: u64, user: u64) {
    with(|s| {
        s.pending.making.retain(|(held, _)| *held != handle);
        if s.user == user && s.held.is_some() {
            s.stale = true;
        }
    });
    announce();
}

/// The chain applied the person's approval of `id`, in `block`: it is held
/// as approved by them as of that block. (The service's event of it, when
/// it comes, changes nothing more. If that event came first, this changes
/// nothing: what came after the event may have undone the approval.)
pub fn confirm(handle: u64, id: u64, user: u64, block: Option<u32>) {
    with(|s| {
        let before = s.pending.approvals.len();
        s.pending.approvals.retain(|(held, _)| *held != handle);
        if s.pending.approvals.len() == before {
            return;
        }
        let Some(held) = s.held.as_mut().filter(|_| s.user == user) else {
            return;
        };
        // (Read at that block or later, it has the approval or what came after it.)
        if block.is_some_and(|block| block <= held.read_at) {
            return;
        }
        if approve(held, id, user) {
            held.block = held.block.max(block.unwrap_or(0));
        }
    });
    announce();
}

// --------------------------------------------------------- the node's answer

/// The query that fills the picture: the subscription's, and a read's.
/// (`user`: the person's name as the host says it. The service takes a name
/// for an account as it takes the text of a number.)
pub fn text(user: &str) -> String {
    format!(
        r#"query {{ sharedOf(person: "{user}") {{ account members {{ account level }} keys needed control public proposals {{ id proposer reason expires control approved rejected methods {{ service method }} }} invites {{ person level by }} }} invitesTo(person: "{user}") {{ account by level members {{ account level }} needed wanted }} }}"#
    )
}

/// The answer to [`text`], as the picture holds it: each account the
/// answer says (as the text of its number) is held as that number. What is
/// no account's text is nobody (0); a row of no account is not held.
pub fn parse(answer: &[u8]) -> Result<Read> {
    let answer = std::str::from_utf8(answer)
        .map_err(|_| Error::new("the auth-multi service's answer is not text"))?;
    let data = crate::data(answer)?;
    let Some(rows) = data["sharedOf"].as_array() else {
        return Err(Error::new(
            "the auth-multi service did not say the person's shared accounts",
        ));
    };
    let word = |value: &Value, name: &str| value[name].as_str().unwrap_or_default().to_string();
    let number = |value: &Value, name: &str| {
        let v = &value[name];
        v.as_u64()
            .or_else(|| v.as_str().and_then(|text| text.parse().ok()))
            .unwrap_or(0)
    };
    let list = |value: &Value, name: &str| value[name].as_array().cloned().unwrap_or_default();
    let account = |value: &Value, name: &str| -> u64 {
        value[name].as_str().and_then(names::number_of).unwrap_or(0)
    };
    let accounts_of = |value: &Value, name: &str| -> Vec<u64> {
        list(value, name)
            .iter()
            .filter_map(|v| v.as_str().and_then(names::number_of))
            .collect()
    };
    let members = |value: &Value| -> Vec<(u64, u32)> {
        list(value, "members")
            .iter()
            .map(|m| (account(m, "account"), number(m, "level") as u32))
            .collect()
    };
    let mut accounts = BTreeMap::new();
    for row in rows {
        let of = account(row, "account");
        if of == 0 {
            continue;
        }
        let mut proposals: Vec<Proposal> = list(row, "proposals")
            .iter()
            .map(|p| Proposal {
                id: number(p, "id"),
                proposer: account(p, "proposer"),
                reason: word(p, "reason"),
                expires: number(p, "expires") as u32,
                control: p["control"].as_bool().unwrap_or(false),
                approved: accounts_of(p, "approved"),
                rejected: accounts_of(p, "rejected"),
                methods: list(p, "methods")
                    .iter()
                    .map(|m| (account(m, "service"), word(m, "method")))
                    .collect(),
            })
            .collect();
        proposals.sort_by_key(|proposal| proposal.id);
        accounts.insert(
            of,
            Account {
                members: members(row),
                keys: number(row, "keys") as u32,
                needed: number(row, "needed") as u32,
                control: number(row, "control") as u32,
                public: row["public"].as_bool().unwrap_or(false),
                proposals,
                invites: {
                    let mut invites: Vec<(u64, u32, u64)> = list(row, "invites")
                        .iter()
                        .map(|o| {
                            (
                                account(o, "person"),
                                number(o, "level") as u32,
                                account(o, "by"),
                            )
                        })
                        .collect();
                    invites.sort();
                    invites
                },
            },
        );
    }
    let Some(rows) = data["invitesTo"].as_array() else {
        return Err(Error::new(
            "the auth-multi service did not say the invites to the person",
        ));
    };
    let mut invites = BTreeMap::new();
    for row in rows {
        let of = account(row, "account");
        if of == 0 {
            continue;
        }
        invites.insert(
            of,
            InviteTo {
                by: account(row, "by"),
                level: number(row, "level") as u32,
                members: members(row),
                needed: number(row, "needed") as u32,
                wanted: number(row, "wanted") as u32,
            },
        );
    }
    Ok(Read { accounts, invites })
}

/// The node's answer of `block` (none: it did not say) becomes what is
/// held, unless what is held was read later. `replay`: the events that
/// came while it was asked for are put into it. Whether what a query
/// selects changed.
fn adopt(read: Read, block: Option<u32>, replay: bool, user: u64) -> bool {
    let service = service();
    with(|s| {
        of_user(s, user);
        let log = std::mem::take(&mut s.log);
        s.stale = false;
        if let (Some(held), Some(block)) = (&s.held, block) {
            if block < held.read_at {
                return false;
            }
        }
        let before = s
            .held
            .as_ref()
            .map(|held| (held.accounts.clone(), held.invites.clone()));
        let at = block.unwrap_or_else(|| s.held.as_ref().map_or(0, |held| held.block));
        let mut held = Held {
            accounts: read.accounts,
            invites: read.invites,
            block: at,
            read_at: at,
        };
        if replay && block.is_some() {
            for (of, body) in &log {
                if *of > held.read_at {
                    // (What it lacks then is read when it is next asked about.)
                    s.stale |= put(&mut held, &mut s.pending, body, *of, service, user).read;
                }
            }
        }
        let changed = before != Some((held.accounts.clone(), held.invites.clone()));
        s.held = Some(held);
        changed
    })
}

/// The node is being asked. When the task ends, or is dropped where it
/// waits (its query was withdrawn), it no longer is, and whoever waits
/// asks for itself.
struct Asking;

impl Drop for Asking {
    fn drop(&mut self) {
        let _ = STATE.try_with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.reading = false;
            }
        });
        let _ = READ.try_with(Signal::notify_all);
    }
}

async fn read_node(user: &str) -> Result<bool> {
    let asked = text(user);
    // Of the block that is held or later, with the block it is of. (A
    // client without that service: the plain query, whose answer says no
    // block.)
    let at = as_of();
    let read = if at > 0 {
        host::read_at(asked.clone(), at).await
    } else {
        host::read(asked.clone()).await
    };
    let (body, block) = match read {
        Ok(read) => (read.body, read.block.map(|block| block.number)),
        Err(_) => (host::query(asked).await?.into_bytes(), None),
    };
    Ok(adopt(parse(&body)?, block, true, names::me()))
}

/// Has the person's shared accounts held and not stale: from the
/// subscription's answer if one is on its way, asking the node otherwise
/// (once, whoever else wants the same just now).
pub async fn ensure() -> Result<()> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "nobody is signed in"));
    }
    enum Next {
        Done,
        Wait,
        Read,
    }
    loop {
        let said = READ.with(Signal::wait);
        let next = with(|s| {
            of_user(s, names::me());
            if s.held.is_some() && !s.stale {
                Next::Done
            } else if s.awaiting_answer || s.reading {
                Next::Wait
            } else {
                s.reading = true;
                s.log.clear();
                Next::Read
            }
        });
        match next {
            Next::Done => return Ok(()),
            Next::Wait => said.await,
            Next::Read => {
                let asking = Asking;
                let result = read_node(&user).await;
                drop(asking);
                if result? {
                    // (What was read is also another open query's to say.)
                    announce();
                }
            }
        }
    }
}

// ------------------------------------------------------ the service's events

fn service() -> u64 {
    AccountNumber::from_exact(crate::api::SERVICE)
        .map(|service| service.value)
        .unwrap_or(0)
}

/// What putting one event into what is held did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Put {
    /// What a query selects changed.
    pub changed: bool,
    /// The person is a member of an account of which nothing is held: the
    /// whole is to be read.
    pub read: bool,
}

/// `member` (a number) approved `id`. Whether anything held changed.
fn approve(held: &mut Held, id: u64, member: u64) -> bool {
    for account in held.accounts.values_mut() {
        if let Some(proposal) = account.proposals.iter_mut().find(|p| p.id == id) {
            let before = proposal.clone();
            if !proposal.approved.contains(&member) {
                proposal.approved.push(member);
            }
            proposal.rejected.retain(|m| *m != member);
            return *proposal != before;
        }
    }
    false
}

fn remove(held: &mut Held, id: u64) -> bool {
    let mut changed = false;
    for account in held.accounts.values_mut() {
        let before = account.proposals.len();
        account.proposals.retain(|p| p.id != id);
        changed |= account.proposals.len() != before;
    }
    changed
}

/// One event of the service, as a subscriber is sent it: put into what is
/// held. An event of an account of which nothing is held, an event that
/// is already in what is held, and what is no event of this service
/// change nothing. AN EVENT NAMES ACCOUNTS BY NUMBER, and by number they
/// are found in what is held: `user` is the person's.
fn put(
    held: &mut Held,
    pending: &mut Pending,
    body: &[u8],
    block: u32,
    service: u64,
    user: u64,
) -> Put {
    let mut out = Put::default();
    let Some((emitter, index, data)) = event_wire::unpack_body(body) else {
        return out;
    };
    if emitter != service {
        return out;
    }
    match index {
        // An approval, a send, a rejection, a withdrawal, an expiry: the
        // proposal's number, its account and who acted.
        1..=5 => {
            let mut r = event_wire::bytes::Reader(data);
            let (Some(id), Some(_account), Some(actor)) = (r.u64(), r.u64(), r.u64()) else {
                return out;
            };
            match index {
                1 => {
                    out.changed = approve(held, id, actor);
                    if actor == user {
                        let before = pending.approvals.len();
                        pending.approvals.retain(|(_, of)| *of != id);
                        out.changed |= pending.approvals.len() != before;
                    }
                }
                3 => {
                    let closed = r.u8() == Some(1);
                    for account in held.accounts.values_mut() {
                        if let Some(proposal) = account.proposals.iter_mut().find(|p| p.id == id) {
                            let before = proposal.clone();
                            if !proposal.rejected.contains(&actor) {
                                proposal.rejected.push(actor);
                            }
                            proposal.approved.retain(|m| *m != actor);
                            out.changed |= *proposal != before;
                        }
                    }
                    if closed {
                        out.changed |= remove(held, id);
                    }
                }
                _ => out.changed = remove(held, id),
            }
        }
        // The two that carry what changed, whole (`auth_multi_core`).
        7..=11 => match AuthMultiUi::decode(1u64 << index, data) {
            // An invite made: to the person (held among their invites,
            // whole, replacing one of the same account), or by an account
            // that is held to somebody else (held of the account).
            Some(AuthMultiUi::Invited {
                account,
                person,
                by,
                level,
                needed,
                wanted,
                members,
            }) => {
                let (account, person, by) = (account.value, person.value, by.value);
                if person == user {
                    let invite = InviteTo {
                        by,
                        level: level as u32,
                        members: members
                            .0
                            .iter()
                            .map(|member| (member.account.value, member.level as u32))
                            .collect(),
                        needed: needed as u32,
                        wanted: wanted as u32,
                    };
                    out.changed = held.invites.get(&account) != Some(&invite);
                    held.invites.insert(account, invite);
                } else if let Some(record) = held.accounts.get_mut(&account) {
                    let before = record.invites.clone();
                    record.invites.retain(|(other, _, _)| *other != person);
                    record.invites.push((person, level as u32, by));
                    record.invites.sort();
                    out.changed = record.invites != before;
                }
            }
            // An invite ended. The person's own: held no more, and nothing
            // of their answer given here shows any more (accepted, the
            // record that names them follows). Another's: no more held of
            // the account.
            Some(AuthMultiUi::InviteClosed {
                account, person, ..
            }) => {
                let (account, person) = (account.value, person.value);
                if person == user {
                    out.changed = held.invites.remove(&account).is_some();
                    let before = pending.answers.len();
                    pending.answers.retain(|(_, of, _)| *of != account);
                    out.changed |= pending.answers.len() != before;
                } else if let Some(record) = held.accounts.get_mut(&account) {
                    let before = record.invites.len();
                    record.invites.retain(|(other, _, _)| *other != person);
                    out.changed = record.invites.len() != before;
                }
            }
            // The person is no member of it any more.
            Some(AuthMultiUi::Removed { account }) => {
                out.changed = held.accounts.remove(&account.value).is_some();
            }
            Some(AuthMultiUi::RecordChanged {
                account,
                members,
                keys,
                needed,
                control,
                public,
            }) => {
                let account = account.value;
                let members: Vec<(u64, u32)> = members
                    .0
                    .iter()
                    .map(|member| (member.account.value, member.level as u32))
                    .collect();
                if !members.iter().any(|(member, _)| *member == user) {
                    // (Told to the members and the account: a record
                    // the person is not in is not the person's to hold.
                    // One who was removed is told that by itself.)
                } else if let Some(record) = held.accounts.get_mut(&account) {
                    let before = record.clone();
                    record.members = members;
                    record.keys = keys as u32;
                    record.needed = needed as u32;
                    record.control = control as u32;
                    record.public = public;
                    // (As the service does when a record changes: what
                    // somebody who no longer approves said is dropped.)
                    let approvers: Vec<u64> = record
                        .members
                        .iter()
                        .filter(|(_, level)| *level == APPROVE)
                        .map(|(member, _)| *member)
                        .collect();
                    for proposal in &mut record.proposals {
                        proposal.approved.retain(|m| approvers.contains(m));
                        proposal.rejected.retain(|m| approvers.contains(m));
                    }
                    out.changed = *record != before;
                } else {
                    out.read = true;
                }
            }
            Some(AuthMultiUi::ProposalMade {
                id,
                account,
                proposer,
                reason,
                expires,
                control,
                approved,
                methods,
            }) => {
                if let Some(record) = held.accounts.get_mut(&account.value) {
                    if !record.proposals.iter().any(|p| p.id == id) {
                        let proposer = proposer.value;
                        record.proposals.push(Proposal {
                            id,
                            approved: if approved { vec![proposer] } else { Vec::new() },
                            proposer,
                            reason: reason.0,
                            expires,
                            control,
                            rejected: Vec::new(),
                            methods: methods
                                .0
                                .iter()
                                .map(|m| (m.service.value, m.method.to_string()))
                                .collect(),
                        });
                        record.proposals.sort_by_key(|p| p.id);
                        out.changed = true;
                    }
                }
            }
            None => {}
        },
        // (0, a proposal was made, and 6, who was added and removed: what
        // 8, 7 and 9 say; 10 and 11 are the invites.)
        _ => {}
    }
    if out.changed {
        held.block = held.block.max(block);
    }
    out
}

/// The events of one block, put into what is held. While the node is
/// being asked they are also kept for its answer.
fn fold(events: &[Vec<u8>], block: u32, user: u64) -> Put {
    let service = service();
    with(|s| {
        let mut out = Put::default();
        if s.user != user {
            return out;
        }
        if s.reading {
            s.log
                .extend(events.iter().map(|body| (block, body.clone())));
        }
        let Some(held) = s.held.as_mut().filter(|held| block > held.read_at) else {
            return out;
        };
        for body in events {
            let put = put(held, &mut s.pending, body, block, service, user);
            out.changed |= put.changed;
            out.read |= put.read;
        }
        s.stale |= out.read;
        out
    })
}

/// The service's events are followed from now on, if they are not: by the
/// host's sign-in and by a query that is opened. What is held from before
/// a subscription that ended is replaced by the next one's answer.
pub fn start() {
    let start = with(|s| {
        if s.running {
            return false;
        }
        s.running = true;
        s.status = Status::Starting;
        s.awaiting_answer = true;
        s.stale |= s.held.is_some();
        true
    });
    if start {
        pcp::spawn(follow());
    }
}

/// One subscription, and when it ends the next, at once: THE HOST holds a
/// subscription until the node can be asked. Nothing here pauses, and
/// nothing here reads because time passed.
async fn follow() -> Result<()> {
    let service = service();
    loop {
        let user = host::user();
        let mut said = false;
        if !user.is_empty() {
            let me = names::me();
            with(|s| of_user(s, me));
            // The block of this subscription's answer, once it came.
            let mut answered = None;
            let mut updates = host::subscribe(text(&user));
            while let Some(Ok(update)) = updates.next().await {
                said = true;
                // (What Home listens for: who may act as an account changed.
                // The account is told BY ITS NAME: the host is asked for one
                // that is not read from its number, for those of one update
                // together. A host that does not say is no reason to tell
                // nobody: such an account is then told as the text of its number.)
                let _ = names::learn_of(
                    update
                        .events
                        .iter()
                        .filter_map(|body| crate::members_changed(body, service)),
                )
                .await;
                for event in crate::to_tell(&update.events, service) {
                    crate::tell(event);
                }
                let mut changed = false;
                if let Some(answer) = &update.answer {
                    // (An answer that cannot be read: a query reads for itself.)
                    if let Ok(read) = parse(answer) {
                        changed |= adopt(read, Some(update.block), false, me);
                        answered = Some(update.block);
                    }
                    with(|s| s.awaiting_answer = false);
                    READ.with(Signal::notify_all);
                } else {
                    let put = fold(&update.events, update.block, me);
                    // (A query that is open reads what is lacking when it is evaluated.)
                    changed |= put.changed | put.read;
                    // The first update after the answer: the events come.
                    if answered.is_some() {
                        changed |= with(|s| {
                            std::mem::replace(&mut s.status, Status::Following) != Status::Following
                        });
                    }
                }
                // (The block's time, where the update says it: after what the
                // block brought was put in, so that what leaves by the time
                // alone is told from what the events took.)
                let fewer = update.time.is_some_and(|time| heard(time, me));
                if changed {
                    announce();
                } else if fewer {
                    // (No list a view reads is another by it: the badge alone is looked at.)
                    crate::badge::look();
                }
            }
        }
        // It ended (the node has no place, the connection was lost, the
        // chain went another way, nobody is signed in): the open queries
        // say so. What is held stays as it is and is not read.
        let was = with(|s| {
            s.awaiting_answer = false;
            s.running = said;
            std::mem::replace(&mut s.status, Status::Ended)
        });
        READ.with(Signal::notify_all);
        if was != Status::Ended {
            announce();
        }
        if !said {
            return Ok(());
        }
    }
}
