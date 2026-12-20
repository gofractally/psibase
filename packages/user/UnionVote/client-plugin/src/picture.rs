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
//! - NOTHING TELLS THE PLUGIN OF A MOTION. What is held of one is as of
//!   the last read.
//! - Nothing here pauses, and nothing here reads because time passed.
//! - Another account signs in: everything held is dropped ([`signed_in`]).
//!
//! After every change [`changed`] is announced: each open query is
//! evaluated again, and says something only where its answer is another.

use crate::api::events::MembersChanged;
use crate::{account_number, checked};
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
    pub opened: String,
    pub closes: String,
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
        opened: text(row, "opened")?,
        closes: text(row, "closes")?,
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
                for motion in motions {
                    held.motions.insert(motion.id, Slot::Found(Rc::new(motion)));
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
                held.motions.insert(
                    id,
                    match motion {
                        Some(motion) => Slot::Found(Rc::new(motion)),
                        None => Slot::Absent,
                    },
                );
                Ok(())
            }
            Err(error) => {
                held.motions
                    .entry(id)
                    .or_insert_with(|| Slot::Failed(error.text().to_string()));
                Err(error)
            }
        }
    })
}

/// Reads the signed-in account's unions, each with its motions.
async fn load_mine(user: u64, name: &str) -> Result<()> {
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
            Need::Mine => load_mine(user, name).await,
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
        match load_mine(user, name).await {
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
            for MembersChanged { account } in crate::to_tell(&update.events, service) {
                // (The views are told as they always were; what is held is brought up to the change.)
                crate::tell(MembersChanged {
                    account: account.clone(),
                });
                if let Some(number) = account_number(&account) {
                    members_changed(&name, number, update.block).await;
                }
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
