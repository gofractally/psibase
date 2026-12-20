//! WHAT THE PLUGIN HOLDS, for the account signed in and for no other: the
//! unions it was asked about and their motions, AS THEY WERE LAST READ. In
//! memory only. Every open live query ([`crate::query::Root`]) is answered
//! from here and from nothing else.
//!
//! FOUND BY AN INDEX, never by going through everything held: a union by
//! its account's number ([`union`]), a motion by its id ([`motion`]), a
//! union's motions by the union's number ([`motions_of`]), the signed-in
//! account's unions as one list ([`mine`]).
//!
//! - READ when a query selects something that is not held, and when a
//!   view says so ([`check`]). A read under way is the read: nothing is
//!   asked a second time meanwhile.
//! - A UNION'S MEMBERS ARE KEPT CURRENT where the node tells this account
//!   of their changes: the service's member-change event names the union,
//!   and that union is read again ([`members_changed`]). The event says
//!   which union and not what changed, so this is one read an event that
//!   carried the members would spare.
//! - A UNION'S MOTIONS ARE KEPT CURRENT for a member of it and for the
//!   union itself: the service says each motion opened, each vote and each
//!   end to them, and what is held is brought up to it with no read
//!   ([`fold`]). One thing an event does not carry: what a motion would
//!   send (its actions). A motion that was heard of and never read is read
//!   once, by its id, when a query first shows it.
//! - THE PLUGIN HAS NO CLOCK. The chain's time is what the service's
//!   events say (when a motion was opened, voted on, ended): a motion's
//!   time left, and that its voting period is over, are as of the newest
//!   time heard or the last read. A period that ends with nobody doing
//!   anything is told by no event; it shows at the next thing heard, or
//!   when a view says to read again.
//! - Nothing here pauses, and nothing here reads because time passed.
//! - Another account signs in: everything held is dropped ([`signed_in`]).
//!
//! After every change [`changed`] is announced: each open query is
//! evaluated again, and says something only where its answer is another.

use crate::api::events::MembersChanged;
use crate::{account_number, checked, Heard, MotionEndedData, MotionOpenedData, VotedData};
use psibase_client_plugin::{host, Error, Result, Signal};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// An account as an answer wrote it, and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub number: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberHeld {
    pub account: Named,
    pub votes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionHeld {
    pub account: Named,
    pub members: Vec<MemberHeld>,
    pub total_votes: u64,
    pub needed: u64,
    pub period: u32,
    pub governed: bool,
    pub changes: u32,
    pub changed: String,
}

impl UnionHeld {
    /// The votes `account` holds; None: it is no member.
    pub fn votes_of(&self, account: u64) -> Option<u32> {
        self.members
            .iter()
            .find(|member| member.account.number == account)
            .map(|member| member.votes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionHeld {
    pub sender: String,
    pub service: String,
    pub method: String,
    pub raw_data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoteHeld {
    pub member: Named,
    pub yes: bool,
    pub votes: u32,
    pub when: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionHeld {
    pub id: u64,
    pub union: Named,
    pub proposer: Named,
    pub title: String,
    pub actions: Vec<ActionHeld>,
    /// `actions` is what the motion would send. False: the motion was heard
    /// of and not read yet, and what it would send is not known.
    pub args: bool,
    pub opened: String,
    pub closes: String,
    /// `closes` in seconds; 0: not known.
    pub closes_secs: u32,
    pub votes: Vec<VoteHeld>,
    pub not_voted: Vec<MemberHeld>,
    pub yes: u64,
    pub no: u64,
    pub total: u64,
    pub needed: u64,
    pub passed: bool,
    pub cannot_pass: bool,
    pub executed: bool,
    pub closed: bool,
    pub state: String,
    pub ended: String,
    pub seconds_left: u32,
}

/// What is held of one thing that was asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot<T> {
    Found(T),
    /// The chain has none.
    Absent,
    /// It could not be read: why.
    Failed(String),
}

/// What a query can need read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The signed-in account's unions, each with its motions.
    Mine,
    /// One union with its motions, by its account's number.
    Union(u64),
    /// One motion, by its id.
    Motion(u64),
}

#[derive(Default)]
struct Held {
    /// The signed-in account's number; 0: nobody.
    user: u64,
    /// The signed-in account's unions, in the chain's order; None: not read.
    mine: Option<Slot<Vec<u64>>>,
    unions: BTreeMap<u64, Slot<Rc<UnionHeld>>>,
    motions: BTreeMap<u64, Slot<Rc<MotionHeld>>>,
    /// A union's motions, the newest first, as the chain listed them.
    motions_of: BTreeMap<u64, Vec<u64>>,
    /// The newest block anything held was read at.
    block: u32,
    /// The block a union with its list of motions, and a motion, was READ at (0: the host did not say).
    union_block: BTreeMap<u64, u32>,
    motion_block: BTreeMap<u64, u32>,
    /// The motions held that are not closed.
    open: BTreeSet<u64>,
    /// The newest time of the chain an event said, seconds.
    time: u32,
    /// A motion heard of whose read failed: why.
    args_failed: BTreeMap<u64, String>,
    /// What is being read now.
    reading: BTreeSet<Need>,
    /// The subscription to the service's events is asked for or held.
    following: bool,
    /// The node answered it: the service's events come.
    followed: bool,
    /// Counts the changes of the account signed in.
    sign_in: u64,
}

thread_local! {
    static HELD: RefCell<Held> = RefCell::new(Held::default());
    /// What is held changed: each open query is evaluated again.
    static CHANGED: Signal = Signal::new();
}

fn with<T>(f: impl FnOnce(&mut Held) -> T) -> T {
    HELD.with(|held| f(&mut held.borrow_mut()))
}

/// What is held changed.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

fn announce() {
    // (Where the module itself is going away there is nobody to tell.)
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// The account `user` is the one signed in: what is held of another is dropped.
pub fn signed_in(user: &str) {
    let user = account_number(user).unwrap_or(0);
    with(|held| {
        if held.user != user {
            // (Whoever followed for the other account stops at the next
            // thing it hears: `follow` is of one sign-in.)
            *held = Held {
                user,
                sign_in: held.sign_in + 1,
                ..Held::default()
            };
        }
    });
}

pub fn user() -> u64 {
    with(|held| held.user)
}

pub fn mine() -> Option<Slot<Vec<u64>>> {
    with(|held| held.mine.clone())
}

pub fn union(account: u64) -> Option<Slot<Rc<UnionHeld>>> {
    with(|held| held.unions.get(&account).cloned())
}

pub fn motion(id: u64) -> Option<Slot<Rc<MotionHeld>>> {
    with(|held| held.motions.get(&id).cloned())
}

/// The union's motions, the newest first; None: not read.
pub fn motions_of(account: u64) -> Option<Vec<u64>> {
    with(|held| held.motions_of.get(&account).cloned())
}

/// Why the read of a motion that was heard of and never read failed.
pub fn args_failed(id: u64) -> Option<String> {
    with(|held| held.args_failed.get(&id).cloned())
}

/// The newest block anything held was read at.
pub fn block() -> u32 {
    with(|held| held.block)
}

/// Whether the node sends this plugin the service's events now.
pub fn followed() -> bool {
    with(|held| held.followed)
}

// ------------------------------------------------- query text and parsing
//
// (With `crate::union_query` and its readers, the plugin's one place of
// query text and answer parsing.)

const UNION: &str =
    "account totalVotes needed period governed changes changed members { account votes }";
const MOTION: &str = "id account proposer title opened closes yes no total needed passed cannotPass executed closed state ended secondsLeft votes { member yes votes when } notVoted { account votes } actions { sender service method rawData }";

fn mine_query(user: &str) -> Result<String> {
    let user = checked(user)?;
    Ok(format!(
        "query {{ unionsOf(member: \"{user}\") {{ account }} }}"
    ))
}

fn union_query(account: &str) -> Result<String> {
    let account = checked(account)?;
    Ok(format!(
        "query {{ union(account: \"{account}\") {{ {UNION} }} motionsOf(account: \"{account}\") {{ {MOTION} }} }}"
    ))
}

fn motion_query(id: u64) -> String {
    format!("query {{ motion(id: \"{id}\") {{ {MOTION} }} }}")
}

fn bad(what: &str) -> Error {
    Error::new(format!("Union Vote's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        return Err(bad(errors[0]["message"].as_str().unwrap_or("refused")));
    }
    Ok(value["data"].take())
}

fn text(row: &Value, name: &str) -> Result<String> {
    row[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| bad(&format!("{name} is missing")))
}

fn number(row: &Value, name: &str) -> Result<u64> {
    row[name]
        .as_u64()
        .or_else(|| row[name].as_str().and_then(|digits| digits.parse().ok()))
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

fn small(row: &Value, name: &str) -> Result<u32> {
    u32::try_from(number(row, name)?).map_err(|_| bad(&format!("{name} is too large")))
}

fn flag(row: &Value, name: &str) -> Result<bool> {
    row[name]
        .as_bool()
        .ok_or_else(|| bad(&format!("{name} is neither true nor false")))
}

fn list<'a>(row: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    row[name]
        .as_array()
        .ok_or_else(|| bad(&format!("{name} is not a list")))
}

fn named(row: &Value, name: &str) -> Result<Named> {
    let text = text(row, name)?;
    let number = account_number(&text).ok_or_else(|| bad(&format!("{name} is not an account")))?;
    Ok(Named { number, text })
}

type Seconds = psio::time::TimePoint<psio::time::Seconds>;

/// A block time as the query service writes it.
fn time_text(seconds: u32) -> String {
    Seconds::from_ticks(seconds as i64)
        .to_rfc3339()
        .unwrap_or_default()
}

/// The seconds of a block time the query service wrote; 0: not one.
fn time_seconds(text: &str) -> u32 {
    Seconds::from_rfc3339(text)
        .ok()
        .and_then(|time| u32::try_from(time.ticks()).ok())
        .unwrap_or(0)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

fn member_of(row: &Value) -> Result<MemberHeld> {
    Ok(MemberHeld {
        account: named(row, "account")?,
        votes: small(row, "votes")?,
    })
}

fn union_of(row: &Value) -> Result<UnionHeld> {
    Ok(UnionHeld {
        account: named(row, "account")?,
        members: list(row, "members")?
            .iter()
            .map(member_of)
            .collect::<Result<_>>()?,
        total_votes: number(row, "totalVotes")?,
        needed: number(row, "needed")?,
        period: small(row, "period")?,
        governed: flag(row, "governed")?,
        changes: small(row, "changes")?,
        changed: text(row, "changed")?,
    })
}

fn motion_of(row: &Value) -> Result<MotionHeld> {
    let state = text(row, "state")?;
    if !matches!(
        state.as_str(),
        "open" | "executed" | "expired" | "withdrawn"
    ) {
        return Err(bad(
            "a state that is none of open, executed, expired, withdrawn",
        ));
    }
    let closes = text(row, "closes")?;
    Ok(MotionHeld {
        id: number(row, "id")?,
        union: named(row, "account")?,
        proposer: named(row, "proposer")?,
        title: text(row, "title")?,
        actions: list(row, "actions")?
            .iter()
            .map(|action| {
                Ok(ActionHeld {
                    sender: text(action, "sender")?,
                    service: text(action, "service")?,
                    method: text(action, "method")?,
                    raw_data: unhex(&text(action, "rawData")?)
                        .ok_or_else(|| bad("an action's arguments are not hex"))?,
                })
            })
            .collect::<Result<_>>()?,
        args: true,
        opened: text(row, "opened")?,
        closes_secs: time_seconds(&closes),
        closes,
        votes: list(row, "votes")?
            .iter()
            .map(|vote| {
                Ok(VoteHeld {
                    member: named(vote, "member")?,
                    yes: flag(vote, "yes")?,
                    votes: small(vote, "votes")?,
                    when: text(vote, "when")?,
                })
            })
            .collect::<Result<_>>()?,
        not_voted: list(row, "notVoted")?
            .iter()
            .map(member_of)
            .collect::<Result<_>>()?,
        yes: number(row, "yes")?,
        no: number(row, "no")?,
        total: number(row, "total")?,
        needed: number(row, "needed")?,
        passed: flag(row, "passed")?,
        cannot_pass: flag(row, "cannotPass")?,
        executed: flag(row, "executed")?,
        closed: flag(row, "closed")?,
        state,
        // (No end yet: null.)
        ended: row["ended"].as_str().unwrap_or_default().to_string(),
        seconds_left: small(row, "secondsLeft")?,
    })
}

// ------------------------------------------------------------------ reads

/// One query of the service: the answer's data, and the block it is of
/// (0: the host does not say).
async fn ask(query: String, at_least: Option<u32>) -> Result<(Value, u32)> {
    let read = match at_least {
        Some(block) => host::read_at(query.clone(), block).await,
        None => host::read(query.clone()).await,
    };
    match read {
        Ok(read) => {
            let text = String::from_utf8(read.body)
                .map_err(|_| Error::new("the service's answer is not text"))?;
            Ok((data(&text)?, read.block.map_or(0, |stamp| stamp.number)))
        }
        // (A host that has no stamped read answers the plain one.)
        Err(error) if error.is_unknown_method() => Ok((data(&host::query(query).await?)?, 0)),
        Err(error) => Err(error),
    }
}

fn read_at_block(held: &mut Held, block: u32) {
    held.block = held.block.max(block);
}

/// `motion` is what is held of its id now, as of a read at `block`.
fn put_motion(held: &mut Held, motion: MotionHeld, block: u32) {
    let id = motion.id;
    if motion.closed {
        held.open.remove(&id);
    } else {
        held.open.insert(id);
    }
    held.motion_block.insert(id, block);
    held.motions.insert(id, Slot::Found(Rc::new(motion)));
}

/// Reads one union with its motions, and holds what was read. `user`: the
/// account it is read for (what is read for an account that is no longer
/// signed in is dropped).
async fn load_union(user: u64, account: u64, at_least: Option<u32>) -> Result<()> {
    let name = psibase_names::account_number_to_string(account);
    let read: Result<(Option<UnionHeld>, Vec<MotionHeld>, u32)> = async {
        let (data, block) = ask(union_query(&name)?, at_least).await?;
        let row = &data["union"];
        if row.is_null() {
            return Ok((None, Vec::new(), block));
        }
        let union = union_of(row)?;
        if union.account.number != account {
            return Err(bad("not the union that was asked about"));
        }
        let motions = list(&data, "motionsOf")?
            .iter()
            .map(motion_of)
            .collect::<Result<Vec<_>>>()?;
        if motions.iter().any(|motion| motion.union.number != account) {
            return Err(bad("a motion of another union"));
        }
        Ok((Some(union), motions, block))
    }
    .await;
    with(|held| {
        if held.user != user {
            return Ok(());
        }
        match read {
            Ok((union, motions, block)) => {
                read_at_block(held, block);
                held.unions.insert(
                    account,
                    match union {
                        Some(union) => Slot::Found(Rc::new(union)),
                        None => Slot::Absent,
                    },
                );
                // (A motion the union no longer lists stays held under its id: it was read, and a query
                // that names it is answered as of that read.)
                held.motions_of
                    .insert(account, motions.iter().map(|motion| motion.id).collect());
                held.union_block.insert(account, block);
                for motion in motions {
                    held.args_failed.remove(&motion.id);
                    put_motion(held, motion, block);
                }
                Ok(())
            }
            Err(error) => {
                // (What was held before stays: only what was never read says why it could not be.)
                held.unions
                    .entry(account)
                    .or_insert_with(|| Slot::Failed(error.text().to_string()));
                Err(error)
            }
        }
    })
}

async fn load_motion(user: u64, id: u64) -> Result<()> {
    let read: Result<(Option<MotionHeld>, u32)> = async {
        let (data, block) = ask(motion_query(id), None).await?;
        let row = &data["motion"];
        if row.is_null() {
            return Ok((None, block));
        }
        let motion = motion_of(row)?;
        if motion.id != id {
            return Err(bad("not the motion that was asked about"));
        }
        Ok((Some(motion), block))
    }
    .await;
    with(|held| {
        if held.user != user {
            return Ok(());
        }
        match read {
            Ok((motion, block)) => {
                read_at_block(held, block);
                held.args_failed.remove(&id);
                match motion {
                    Some(motion) => put_motion(held, motion, block),
                    None => {
                        held.open.remove(&id);
                        held.motions.insert(id, Slot::Absent);
                    }
                }
                Ok(())
            }
            Err(error) => {
                match held.motions.get(&id) {
                    // (Heard of and never read: what is held of it cannot be shown, and this is why.)
                    Some(Slot::Found(motion)) if !motion.args => {
                        held.args_failed.insert(id, error.text().to_string());
                    }
                    Some(_) => {}
                    None => {
                        held.motions
                            .insert(id, Slot::Failed(error.text().to_string()));
                    }
                }
                Err(error)
            }
        }
    })
}

/// Reads the signed-in account's unions, each with its motions.
/// Reads the unions `name` is a member of, and each of them: all of them
/// with `again`, else those that are not held. (One that is held is kept
/// current by what the service says to its members, and is not read for
/// being listed.)
async fn load_mine(user: u64, name: &str, again: bool) -> Result<()> {
    let read: Result<(Vec<u64>, u32)> = async {
        let (data, block) = ask(mine_query(name)?, None).await?;
        let unions = list(&data, "unionsOf")?
            .iter()
            .map(|row| named(row, "account").map(|account| account.number))
            .collect::<Result<Vec<_>>>()?;
        Ok((unions, block))
    }
    .await;
    let unions = match read {
        Ok((unions, block)) => {
            with(|held| {
                if held.user == user {
                    read_at_block(held, block)
                }
            });
            unions
        }
        Err(error) => {
            with(|held| {
                if held.user == user && held.mine.is_none() {
                    held.mine = Some(Slot::Failed(error.text().to_string()));
                }
            });
            return Err(error);
        }
    };
    let mut failed = None;
    for account in &unions {
        if !again && with(|held| matches!(held.unions.get(account), Some(Slot::Found(_)))) {
            continue;
        }
        if let Err(error) = load_union(user, *account, None).await {
            failed.get_or_insert(error);
        }
    }
    with(|held| {
        if held.user == user {
            held.mine = Some(Slot::Found(unions));
        }
    });
    failed.map_or(Ok(()), Err)
}

/// Has `needs` read, each once: one that is being read already is left to
/// that read. `name`: the signed-in account as the host says it.
pub async fn ensure(name: &str, needs: &BTreeSet<Need>) {
    // (0: nobody is signed in. What is public is read for nobody too.)
    let user = account_number(name).unwrap_or(0);
    if with(|held| held.user != user) {
        return;
    }
    let mut read = false;
    for need in needs {
        if !with(|held| held.reading.insert(*need)) {
            continue;
        }
        // (A read that fails is that thing's answer: the query says why.)
        let _ = match need {
            Need::Mine => load_mine(user, name, false).await,
            Need::Union(account) => load_union(user, *account, None).await,
            Need::Motion(id) => load_motion(user, *id).await,
        };
        with(|held| held.reading.remove(need));
        read = true;
    }
    if read {
        announce();
    }
}

/// One of `needs` is being read for another query: that read says when it
/// ended ([`changed`]).
pub fn being_read(needs: &BTreeSet<Need>) -> bool {
    with(|held| needs.iter().any(|need| held.reading.contains(need)))
}

/// A query that is opened reads again what could not be read before.
pub fn forget_failures() {
    with(|held| {
        if matches!(held.mine, Some(Slot::Failed(_))) {
            held.mine = None;
        }
        held.unions
            .retain(|_, slot| !matches!(slot, Slot::Failed(_)));
        held.motions
            .retain(|_, slot| !matches!(slot, Slot::Failed(_)));
        held.args_failed.clear();
    });
}

/// A VIEW SAYS TO READ AGAIN (the person did something, or went
/// somewhere): everything held is read once more, now. The first failure
/// is the call's.
pub async fn check(name: &str) -> Result<()> {
    let user = account_number(name).unwrap_or(0);
    signed_in(name);
    let (mine, unions, motions) = with(|held| {
        let listed: BTreeSet<u64> = held.motions_of.values().flatten().copied().collect();
        (
            held.mine.is_some(),
            held.unions.keys().copied().collect::<Vec<_>>(),
            // (A motion one of the unions lists is read with its union.)
            held.motions
                .keys()
                .copied()
                .filter(|id| !listed.contains(id))
                .collect::<Vec<_>>(),
        )
    });
    let mut failed = None;
    let mut read: BTreeSet<u64> = BTreeSet::new();
    if mine {
        match load_mine(user, name, true).await {
            // (Each union of the list was read with it.)
            Ok(()) => {
                if let Some(Slot::Found(unions)) = with(|held| held.mine.clone()) {
                    read.extend(unions);
                }
            }
            Err(error) => failed = Some(error),
        }
    }
    for account in unions {
        if !read.contains(&account) {
            if let Err(error) = load_union(user, account, None).await {
                failed.get_or_insert(error);
            }
        }
    }
    for id in motions {
        if let Err(error) = load_motion(user, id).await {
            failed.get_or_insert(error);
        }
    }
    announce();
    failed.map_or(Ok(()), Err)
}

// ---------------------------------------------------------------- events

/// THE MEMBERS OF A UNION CHANGED, the node said in block `block`. A union
/// that is held is read again, as of that block or later; so is the
/// signed-in account's list of unions where it is held (the account may
/// have been added to the union, or taken out of it). A union nobody asked
/// about is not read.
async fn members_changed(name: &str, account: u64, block: u32) {
    let user = account_number(name).unwrap_or(0);
    let (holds, mine) = with(|held| {
        (
            held.user == user && user != 0 && held.unions.contains_key(&account),
            held.user == user && user != 0 && held.mine.is_some(),
        )
    });
    if !holds && !mine {
        return;
    }
    let _ = load_union(user, account, Some(block)).await;
    with(|held| {
        if held.user != user {
            return;
        }
        // (Whether the account is one of the union's members now is in what was just read.)
        let member = matches!(held.unions.get(&account), Some(Slot::Found(union))
            if union.governed && union.votes_of(user).is_some());
        if let Some(Slot::Found(unions)) = &mut held.mine {
            match (member, unions.contains(&account)) {
                (true, false) => unions.push(account),
                (false, true) => unions.retain(|other| *other != account),
                _ => {}
            }
        }
    });
    announce();
}

/// Whether something said in `block` is news to what was read at `read`.
/// (A read is of its block's end. A host that says no block: every event
/// is taken, and each fold leaves alone what already has it.)
fn newer(read: Option<&u32>, block: u32) -> bool {
    block == 0 || read.map_or(true, |read| *read == 0 || *read < block)
}

/// An account by its number, worded as `among` words it; else by the text of its number.
fn name_of(number: u64, among: &[MemberHeld]) -> Named {
    among
        .iter()
        .find(|member| member.account.number == number)
        .map(|member| member.account.clone())
        .unwrap_or_else(|| Named {
            number,
            text: psibase_names::account_number_to_string(number),
        })
}

/// The block a motion was read at (what a fold leaves as it is).
fn read_block(held: &Held, id: u64) -> u32 {
    held.motion_block.get(&id).copied().unwrap_or(0)
}

/// THE CHAIN'S TIME IS `now`, an event of `block` said. Every motion held
/// that is not closed has that much less time left, and one whose voting
/// period is over is closed (`expired`, with no end yet, as the query
/// service says it). Whether anything changed.
fn heard_time(held: &mut Held, now: u32, block: u32) -> bool {
    if now <= held.time {
        return false;
    }
    held.time = now;
    let mut changed = false;
    for id in held.open.clone() {
        let Some(Slot::Found(motion)) = held.motions.get(&id).cloned() else {
            continue;
        };
        if motion.closes_secs == 0 || !newer(held.motion_block.get(&id), block) {
            continue;
        }
        let left = motion.closes_secs.saturating_sub(now);
        let over = now >= motion.closes_secs;
        if left == motion.seconds_left && !over {
            continue;
        }
        let mut motion = (*motion).clone();
        motion.seconds_left = left;
        if over {
            motion.closed = true;
            motion.state = "expired".to_string();
        }
        let read = read_block(held, id);
        put_motion(held, motion, read);
        changed = true;
    }
    changed
}

/// A MOTION WAS OPENED at a union that is held: it is the first of the
/// union's motions, as the event says it. What it would send is not in
/// the event (`args`).
fn opened(held: &mut Held, event: &MotionOpenedData, block: u32) -> bool {
    let Some(Slot::Found(union)) = held.unions.get(&event.account).cloned() else {
        return false;
    };
    if !newer(held.union_block.get(&event.account), block) {
        return false;
    }
    let Some(list) = held.motions_of.get(&event.account) else {
        return false;
    };
    // (Ids only grow: one that is not newer than the newest listed was read with the list, or is gone.)
    if list.first().is_some_and(|newest| *newest >= event.id) || list.contains(&event.id) {
        return false;
    }
    let proposer = name_of(event.proposer, &union.members);
    let voted = event.voted_yes;
    let motion = MotionHeld {
        id: event.id,
        union: union.account.clone(),
        proposer: proposer.clone(),
        title: event.title.0.clone(),
        actions: Vec::new(),
        args: false,
        opened: time_text(event.opened),
        closes: time_text(event.closes),
        closes_secs: event.closes,
        votes: if voted {
            vec![VoteHeld {
                member: proposer,
                yes: true,
                votes: event.votes,
                when: time_text(event.opened),
            }]
        } else {
            Vec::new()
        },
        not_voted: union
            .members
            .iter()
            .filter(|member| !(voted && member.account.number == event.proposer))
            .cloned()
            .collect(),
        yes: if voted { event.votes as u64 } else { 0 },
        no: 0,
        total: union.total_votes,
        needed: union.needed,
        passed: event.passed,
        cannot_pass: false,
        executed: false,
        closed: false,
        state: "open".to_string(),
        ended: String::new(),
        seconds_left: event.closes.saturating_sub(event.opened),
    };
    // (As of just before this block: what the same block says of it after is news to it.)
    put_motion(held, motion, block.saturating_sub(1));
    if let Some(list) = held.motions_of.get_mut(&event.account) {
        list.insert(0, event.id);
    }
    heard_time(held, event.opened, block);
    true
}

/// A MEMBER VOTED on a motion that is held: its vote is added, with the
/// service's own count after it.
fn voted(held: &mut Held, event: &VotedData, block: u32) -> bool {
    let Some(Slot::Found(motion)) = held.motions.get(&event.id).cloned() else {
        return false;
    };
    if !newer(held.motion_block.get(&event.id), block)
        || motion.state != "open"
        || motion
            .votes
            .iter()
            .any(|vote| vote.member.number == event.member)
    {
        return false;
    }
    let mut motion = (*motion).clone();
    let member = name_of(event.member, &motion.not_voted);
    motion
        .not_voted
        .retain(|other| other.account.number != event.member);
    motion.votes.push(VoteHeld {
        member,
        yes: event.yes,
        votes: event.votes,
        when: time_text(event.when),
    });
    if event.yes {
        motion.yes += event.votes as u64;
    } else {
        motion.no += event.votes as u64;
    }
    motion.passed = event.passed;
    motion.cannot_pass = event.cannot_pass;
    let read = read_block(held, event.id);
    put_motion(held, motion, read);
    heard_time(held, event.when, block);
    true
}

/// A MOTION ENDED: one that is held says how and when; and the ended
/// motions the chain no longer keeps leave the union's list, and one of
/// them that is held is held as what the chain has of it now: nothing.
fn ended(held: &mut Held, event: &MotionEndedData, block: u32) -> bool {
    let mut changed = false;
    if let Some(Slot::Found(motion)) = held.motions.get(&event.id).cloned() {
        let state = match event.state {
            1 => "executed",
            2 => "expired",
            3 => "withdrawn",
            _ => return false,
        };
        // (Open, or closed by the time alone: it has no end yet.)
        if newer(held.motion_block.get(&event.id), block) && motion.ended.is_empty() {
            let mut motion = (*motion).clone();
            motion.state = state.to_string();
            motion.closed = true;
            motion.executed = event.state == 1;
            motion.passed = motion.passed || motion.executed;
            motion.ended = time_text(event.ended);
            motion.seconds_left = 0;
            let read = read_block(held, event.id);
            put_motion(held, motion, read);
            changed = true;
        }
    }
    if !event.forgotten.0.is_empty() && newer(held.union_block.get(&event.account), block) {
        if let Some(list) = held.motions_of.get_mut(&event.account) {
            let before = list.len();
            list.retain(|id| !event.forgotten.0.contains(id));
            changed |= list.len() != before;
        }
    }
    for id in &event.forgotten.0 {
        if matches!(held.motions.get(id), Some(Slot::Found(_)))
            && newer(held.motion_block.get(id), block)
        {
            held.open.remove(id);
            held.motions.insert(*id, Slot::Absent);
            changed = true;
        }
    }
    changed |= heard_time(held, event.ended, block);
    changed
}

/// WHAT THE SERVICE SAID OF A MOTION in block `block`, for the account
/// `user`: what is held is brought up to it. Nothing is read. What is not
/// held stays not held. Whether anything held changed.
pub fn fold(user: u64, event: &Heard, block: u32) -> bool {
    with(|held| {
        if held.user != user || user == 0 {
            return false;
        }
        let changed = match event {
            Heard::Members(_) => false,
            Heard::Opened(event) => opened(held, event, block),
            Heard::Voted(event) => voted(held, event, block),
            Heard::Ended(event) => ended(held, event, block),
        };
        if changed {
            // (What is held is as of that block now.)
            read_at_block(held, block);
        }
        changed
    })
}

/// Follows the service's events for the account that is signed in, if
/// they are not followed already. (With nobody signed in it ends at once.)
pub fn start_following() {
    if with(|held| std::mem::replace(&mut held.following, true)) {
        return;
    }
    psibase_client_plugin::spawn(follow(with(|held| held.sign_in)));
}

/// One subscription, and when it ends the next, at once. THE HOST holds a
/// subscription until the node can be asked; nothing here pauses. It ends
/// for good when nobody is signed in, or when another account signs in:
/// the sign-in starts the next.
async fn follow(sign_in: u64) -> Result<()> {
    let current = || with(|held| held.sign_in == sign_in);
    let service = psibase_names::account_number_from_str(crate::api::SERVICE);
    loop {
        let name = host::user();
        let Ok(query) = mine_query(&name) else {
            break;
        };
        let mut updates = host::subscribe(query);
        loop {
            let update = updates.next().await;
            if !current() {
                // (Another account signed in: its own following is under way, and what the node still
                // says for this one, or its ending, is nobody's.)
                return Ok(());
            }
            let Some(Ok(update)) = update else { break };
            if !with(|held| std::mem::replace(&mut held.followed, true)) {
                announce();
            }
            // EACH THING THE SERVICE SAID, in the order it said it.
            let user = account_number(&name).unwrap_or(0);
            let mut folded = false;
            for body in &update.events {
                match crate::heard(body, service) {
                    Some(Heard::Members(account)) => {
                        // (The views are told as they always were; what is held is brought up to the change.)
                        crate::tell(MembersChanged {
                            account: account.clone(),
                        });
                        if let Some(number) = account_number(&account) {
                            members_changed(&name, number, update.block).await;
                        }
                    }
                    Some(event) => folded |= fold(user, &event, update.block),
                    None => {}
                }
            }
            if folded {
                announce();
            }
        }
        if with(|held| std::mem::replace(&mut held.followed, false)) {
            announce();
        }
    }
    with(|held| {
        held.following = false;
        held.followed = false;
    });
    Ok(())
}
