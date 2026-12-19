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

use crate::api::live::{Group, Invite, Invited, Person, Sends, Waiting, APPROVE};
use auth_multi_core::ui::AuthMultiUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, kind, Error, Result, Signal};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// An open proposal as it is recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Proposal {
    pub id: u64,
    pub proposer: String,
    pub reason: String,
    pub expires: u32,
    pub control: bool,
    pub approved: Vec<String>,
    pub rejected: Vec<String>,
    /// (service, method), in order.
    pub methods: Vec<(String, String)>,
}

/// An account the person is a member of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Account {
    /// (account, level), each once.
    pub members: Vec<(String, u32)>,
    pub keys: u32,
    pub needed: u32,
    pub control: u32,
    pub public: bool,
    /// By number.
    pub proposals: Vec<Proposal>,
    /// Its invites that are not accepted: (person, level, by), by person.
    pub invites: Vec<(String, u32, String)>,
}

/// Invites to the person and not accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InviteTo {
    pub by: String,
    pub level: u32,
    /// (account, level), each once: who has accepted.
    pub members: Vec<(String, u32)>,
    pub needed: u32,
    pub wanted: u32,
}

/// What the node answers the picture's query with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Read {
    pub accounts: BTreeMap<String, Account>,
    /// By the account's name.
    pub invites: BTreeMap<String, InviteTo>,
}

/// What the person did here that the chain has not yet said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pending {
    /// Approvals: (handle, proposal).
    approvals: Vec<(u64, u64)>,
    /// Answers to invites: (handle, account, accepted).
    answers: Vec<(u64, String, bool)>,
    /// Accounts being made: (handle, name).
    making: Vec<(u64, String)>,
}

impl Account {
    fn approver(&self, name: &str) -> bool {
        self.members
            .iter()
            .any(|(member, level)| member == name && *level == APPROVE)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    accounts: BTreeMap<String, Account>,
    invites: BTreeMap<String, InviteTo>,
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
    /// Whose picture this is.
    user: String,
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
fn of_user(s: &mut State, user: &str) {
    if s.user != user {
        s.user = user.to_string();
        s.held = None;
        s.stale = false;
        s.pending = Pending::default();
        s.log.clear();
    }
}

/// The person's shared accounts as they are held, with the approvals
/// given here laid over them, and whether any such approval shows.
pub fn groups(user: &str) -> (Vec<Group>, bool) {
    with(|s| {
        let mut any = false;
        let Some(held) = s.held.as_ref().filter(|_| s.user == user) else {
            return (Vec::new(), false);
        };
        let groups = held
            .accounts
            .iter()
            .map(|(name, account)| Group {
                account: name.clone(),
                people: account
                    .members
                    .iter()
                    .map(|(account, level)| Person {
                        account: account.clone(),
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
                        let has = proposal.approved.iter().any(|member| member == user);
                        let pending =
                            !has && s.pending.approvals.iter().any(|(_, id)| *id == proposal.id);
                        any |= pending;
                        Waiting {
                            id: proposal.id,
                            proposer: proposal.proposer.clone(),
                            reason: proposal.reason.clone(),
                            expires: proposal.expires,
                            control: proposal.control,
                            approved: proposal.approved.clone(),
                            rejected: proposal.rejected.clone(),
                            needed: if proposal.control {
                                account.control
                            } else {
                                account.needed
                            },
                            yours: !has && account.approver(user),
                            pending,
                            sends: proposal
                                .methods
                                .iter()
                                .map(|(service, method)| Sends {
                                    service: service.clone(),
                                    method: method.clone(),
                                })
                                .collect(),
                        }
                    })
                    .collect(),
                invited: account
                    .invites
                    .iter()
                    .map(|(person, level, by)| Invited {
                        account: person.clone(),
                        level: *level,
                        by: by.clone(),
                    })
                    .collect(),
            })
            .collect();
        (groups, any)
    })
}

/// The invites to the person as it is held, with their answers
/// given here laid over it, and whether any such answer shows.
pub fn invites(user: &str) -> (Vec<Invite>, bool) {
    with(|s| {
        let mut any = false;
        let Some(held) = s.held.as_ref().filter(|_| s.user == user) else {
            return (Vec::new(), false);
        };
        let invites = held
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
                    account: account.clone(),
                    by: invite.by.clone(),
                    level: invite.level,
                    people: invite
                        .members
                        .iter()
                        .map(|(account, level)| Person {
                            account: account.clone(),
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
        (invites, any)
    })
}

/// The accounts the person is making here that the chain has not yet said.
pub fn creating(user: &str) -> Vec<String> {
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

/// The person answers the invite of `account` now (`accepted`, or
/// declined): it shows at once, as not yet confirmed. The handle is given
/// to [`confirm_answer`] or [`drop_pending`].
pub fn begin_answer(account: &str, accepted: bool) -> u64 {
    let handle = with(|s| {
        s.next += 1;
        s.pending
            .answers
            .push((s.next, account.to_string(), accepted));
        s.next
    });
    announce();
    handle
}

/// The chain applied the person's answer, in `block`: the invite is held
/// no more. Having accepted, the person is a member of an account of
/// which nothing is held: the whole is read when it is next asked about.
/// (If the service's event of it came first, this changes nothing.)
pub fn confirm_answer(handle: u64, account: &str, accepted: bool, user: &str, block: Option<u32>) {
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
        if held.invites.remove(account).is_some() {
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
pub fn confirm_making(handle: u64, user: &str) {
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
pub fn confirm(handle: u64, id: u64, user: &str, block: Option<u32>) {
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

/// The chain applied the person's approval of `id` AND ITS SEND, in
/// `block`: it is no longer open. (The service's events of it, when they
/// come, change nothing more.)
pub fn confirm_sent(handle: u64, id: u64, user: &str, block: Option<u32>) {
    with(|s| s.pending.approvals.retain(|(held, _)| *held != handle));
    sent(id, user, block);
}

/// The chain applied the person's send of `id`, in `block`: it is held as
/// open no more, as of that block. (Read at that block or later, what is
/// held has that already.)
pub fn sent(id: u64, user: &str, block: Option<u32>) {
    with(|s| {
        let Some(held) = s.held.as_mut().filter(|_| s.user == user) else {
            return;
        };
        if block.is_some_and(|block| block <= held.read_at) {
            return;
        }
        if remove(held, id) {
            held.block = held.block.max(block.unwrap_or(0));
        }
    });
    announce();
}

// --------------------------------------------------------- the node's answer

/// The query that fills the picture: the subscription's, and a read's.
pub fn text(user: &str) -> String {
    format!(
        r#"query {{ sharedOf(person: "{user}") {{ account members {{ account level }} keys needed control public proposals {{ id proposer reason expires control approved rejected methods {{ service method }} }} invites {{ person level by }} }} invitesTo(person: "{user}") {{ account by level members {{ account level }} needed wanted }} }}"#
    )
}

/// The answer to [`text`], as the picture holds it.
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
    let names = |value: &Value, name: &str| -> Vec<String> {
        list(value, name)
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    };
    let mut accounts = BTreeMap::new();
    for row in rows {
        let mut proposals: Vec<Proposal> = list(row, "proposals")
            .iter()
            .map(|p| Proposal {
                id: number(p, "id"),
                proposer: word(p, "proposer"),
                reason: word(p, "reason"),
                expires: number(p, "expires") as u32,
                control: p["control"].as_bool().unwrap_or(false),
                approved: names(p, "approved"),
                rejected: names(p, "rejected"),
                methods: list(p, "methods")
                    .iter()
                    .map(|m| (word(m, "service"), word(m, "method")))
                    .collect(),
            })
            .collect();
        proposals.sort_by_key(|proposal| proposal.id);
        accounts.insert(
            word(row, "account"),
            Account {
                members: list(row, "members")
                    .iter()
                    .map(|m| (word(m, "account"), number(m, "level") as u32))
                    .collect(),
                keys: number(row, "keys") as u32,
                needed: number(row, "needed") as u32,
                control: number(row, "control") as u32,
                public: row["public"].as_bool().unwrap_or(false),
                proposals,
                invites: {
                    let mut invites: Vec<(String, u32, String)> = list(row, "invites")
                        .iter()
                        .map(|o| (word(o, "person"), number(o, "level") as u32, word(o, "by")))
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
        invites.insert(
            word(row, "account"),
            InviteTo {
                by: word(row, "by"),
                level: number(row, "level") as u32,
                members: list(row, "members")
                    .iter()
                    .map(|m| (word(m, "account"), number(m, "level") as u32))
                    .collect(),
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
fn adopt(read: Read, block: Option<u32>, replay: bool, user: &str) -> bool {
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
    Ok(adopt(parse(&body)?, block, true, user))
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
            of_user(s, &user);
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

/// `member` approved `id`. Whether anything held changed.
fn approve(held: &mut Held, id: u64, member: &str) -> bool {
    for account in held.accounts.values_mut() {
        if let Some(proposal) = account.proposals.iter_mut().find(|p| p.id == id) {
            let before = proposal.clone();
            if !proposal.approved.iter().any(|m| m == member) {
                proposal.approved.push(member.to_string());
            }
            proposal.rejected.retain(|m| m != member);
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
/// change nothing.
fn put(
    held: &mut Held,
    pending: &mut Pending,
    body: &[u8],
    block: u32,
    service: u64,
    user: &str,
) -> Put {
    let mut out = Put::default();
    let Some((emitter, index, data)) = event_wire::unpack_body(body) else {
        return out;
    };
    if emitter != service {
        return out;
    }
    let name = |account: u64| AccountNumber::new(account).to_string();
    match index {
        // An approval, a send, a rejection, a withdrawal, an expiry: the
        // proposal's number, its account and who acted.
        1..=5 => {
            let mut r = event_wire::bytes::Reader(data);
            let (Some(id), Some(_account), Some(actor)) = (r.u64(), r.u64(), r.u64()) else {
                return out;
            };
            let actor = name(actor);
            match index {
                1 => {
                    out.changed = approve(held, id, &actor);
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
                            if !proposal.rejected.iter().any(|m| *m == actor) {
                                proposal.rejected.push(actor.clone());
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
                let (account, person, by) =
                    (account.to_string(), person.to_string(), by.to_string());
                if person == user {
                    let invite = InviteTo {
                        by,
                        level: level as u32,
                        members: members
                            .0
                            .iter()
                            .map(|member| (member.account.to_string(), member.level as u32))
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
                let (account, person) = (account.to_string(), person.to_string());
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
                out.changed = held.accounts.remove(&account.to_string()).is_some();
            }
            Some(AuthMultiUi::RecordChanged {
                account,
                members,
                keys,
                needed,
                control,
                public,
            }) => {
                let account = account.to_string();
                let members: Vec<(String, u32)> = members
                    .0
                    .iter()
                    .map(|member| (member.account.to_string(), member.level as u32))
                    .collect();
                if !members.iter().any(|(member, _)| member == user) {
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
                    let approvers: Vec<String> = record
                        .members
                        .iter()
                        .filter(|(_, level)| *level == APPROVE)
                        .map(|(member, _)| member.clone())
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
                if let Some(record) = held.accounts.get_mut(&account.to_string()) {
                    if !record.proposals.iter().any(|p| p.id == id) {
                        let proposer = proposer.to_string();
                        record.proposals.push(Proposal {
                            id,
                            approved: if approved {
                                vec![proposer.clone()]
                            } else {
                                Vec::new()
                            },
                            proposer,
                            reason: reason.0,
                            expires,
                            control,
                            rejected: Vec::new(),
                            methods: methods
                                .0
                                .iter()
                                .map(|m| (m.service.to_string(), m.method.to_string()))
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
fn fold(events: &[Vec<u8>], block: u32, user: &str) -> Put {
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
            with(|s| of_user(s, &user));
            // The block of this subscription's answer, once it came.
            let mut answered = None;
            let mut updates = host::subscribe(text(&user));
            while let Some(Ok(update)) = updates.next().await {
                said = true;
                // (What Home listens for: who may act as an account changed.)
                for event in crate::to_tell(&update.events, service) {
                    crate::tell(event);
                }
                let mut changed = false;
                if let Some(answer) = &update.answer {
                    // (An answer that cannot be read: a query reads for itself.)
                    if let Ok(read) = parse(answer) {
                        changed |= adopt(read, Some(update.block), false, &user);
                        answered = Some(update.block);
                    }
                    with(|s| s.awaiting_answer = false);
                    READ.with(Signal::notify_all);
                } else {
                    let put = fold(&update.events, update.block, &user);
                    // (A query that is open reads what is lacking when it is evaluated.)
                    changed |= put.changed | put.read;
                    // The first update after the answer: the events come.
                    if answered.is_some() {
                        changed |= with(|s| {
                            std::mem::replace(&mut s.status, Status::Following) != Status::Following
                        });
                    }
                }
                if changed {
                    announce();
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
