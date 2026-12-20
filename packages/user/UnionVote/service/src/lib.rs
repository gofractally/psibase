//! `union-vote`: a demonstration auth service with rules of its own.
//!
//! An account that selects this service is a UNION: a list of members,
//! each an account holding a number of VOTES, and a voting period.
//!
//! The union acts in one way only: by MOTION.
//!
//! - A member opens a motion (`propose`): a title and the actions the
//!   union is to send. Opening a motion is not a vote, unless the member
//!   says so in the same action (`voteYes`).
//! - Members vote yes or no, each as itself, once (`vote`). A member's
//!   vote weighs what the member holds when the votes are counted.
//! - A motion has PASSED when its yes votes are more than half of ALL the
//!   union's votes (not of the votes cast), and it has not closed. The
//!   voting period runs from the opening; at its end the motion closes.
//! - A motion that has passed is carried out by `execute`: this service
//!   sends its actions as the union, in order. Anybody may send
//!   `execute`. Sent by the union itself, as the ONE action of a
//!   transaction with NO SIGNATURE, it is accepted by `checkAuthSys`
//!   (and by nothing else), so the union is billed for what it does.
//!
//! HOW THE ACTIONS ARE SENT. `execute` calls `transact::runAs` for each
//! action. This service is the union's auth service, and transact asks
//! nobody else about an action an account's own auth service sends for
//! it. (The same as `auth-multi::sendPreApproved`.)
//!
//! WHAT A MEMBER'S SIGNATURE IS WORTH: a vote. `checkAuthSys` says no to
//! every transaction sent as the union, whatever keys signed it, except
//! the one above. `isAuthSys` says no to every set of authorizers: no
//! group of members stands in for a motion.
//!
//! Changing the members (`setUnion`) is sent by the union: once the
//! account is under this service, that is by a motion.
//!
//! Every change of the members is told to `roles`, the registry: each
//! member may act as the union at the level "approve". This service
//! only calls the registry; it reads none of its rows.
#![allow(non_snake_case)]

use psibase::{AccountNumber, Action, MethodNumber};

/// The most members a union has.
pub const MAX_MEMBERS: usize = 32;
/// The most votes one member holds.
pub const MAX_VOTES: u32 = 1_000_000;
/// The most actions a motion holds, and the most bytes of their arguments.
pub const MAX_ACTIONS: usize = 16;
pub const MAX_ACTION_BYTES: usize = 64 * 1024;
/// The most bytes of a motion's title.
pub const MAX_TITLE_BYTES: usize = 120;
/// A voting period is at least this long, and at most that long (seconds).
pub const MIN_PERIOD: u32 = 60;
pub const MAX_PERIOD: u32 = 30 * 24 * 60 * 60;
/// The most open motions one union has.
pub const MAX_OPEN: usize = 32;
/// The most ended motions kept for one union (the oldest is erased).
pub const MAX_PAST: usize = 32;

/// Where a motion stands (`Motion::state`).
pub const OPEN: u8 = 0;
pub const EXECUTED: u8 = 1;
/// Its voting period ended before it was carried out.
pub const EXPIRED: u8 = 2;
/// Its proposer took it back.
pub const WITHDRAWN: u8 = 3;

/// The word of a state, as the queries give it. An open motion whose
/// period has ended reads `expired` whether or not it was closed yet.
pub fn state_word(state: u8) -> &'static str {
    match state {
        EXECUTED => "executed",
        EXPIRED => "expired",
        WITHDRAWN => "withdrawn",
        _ => "open",
    }
}

/// THE HASH OF AN ACTION an account sends, by which anybody asks whether
/// the account is working on sending it: the SHA-256 of the service
/// (8 bytes, least significant first), the method (the same) and the
/// packed arguments. The same as `auth-multi`'s.
pub fn action_hash(service: AccountNumber, method: MethodNumber, rawData: &[u8]) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(16 + rawData.len());
    bytes.extend_from_slice(&service.value.to_le_bytes());
    bytes.extend_from_slice(&method.value.to_le_bytes());
    bytes.extend_from_slice(rawData);
    psibase::sha256(&bytes)
}

/// The count of a motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// Votes held by members who voted yes, and no.
    pub yes: u64,
    pub no: u64,
    /// All the union's votes.
    pub total: u64,
}

impl Tally {
    /// More than half of ALL votes said yes.
    pub fn passed(&self) -> bool {
        self.yes * 2 > self.total
    }

    /// The fewest yes votes that pass.
    pub fn needed(&self) -> u64 {
        self.total / 2 + 1
    }

    /// Even if everybody who has not voted said yes, it would not pass.
    pub fn cannot_pass(&self) -> bool {
        (self.total - self.no) * 2 <= self.total
    }
}

/// Counts `motion` by the union as it is now: a vote weighs what its
/// member holds now, each member once; a vote of somebody who is no
/// longer a member weighs nothing.
pub fn tally(union: &tables::Union, motion: &tables::Motion) -> Tally {
    let mut tally = Tally {
        yes: 0,
        no: 0,
        total: 0,
    };
    for member in &union.members {
        let votes = member.votes as u64;
        tally.total += votes;
        match motion.votes.iter().find(|v| v.member == member.account) {
            Some(vote) if vote.yes => tally.yes += votes,
            Some(_) => tally.no += votes,
            None => {}
        }
    }
    tally
}

impl tables::Union {
    /// The votes `who` holds: none, somebody who is not a member.
    pub fn votes_of(&self, who: AccountNumber) -> Option<u32> {
        self.members
            .iter()
            .find(|m| m.account == who)
            .map(|m| m.votes)
    }
}

impl tables::Motion {
    /// Open, and its voting period has not ended.
    pub fn is_open(&self, now: u32) -> bool {
        self.state == OPEN && now < self.closes
    }

    /// Whether `action` (its service, method and arguments) is one of
    /// this motion's.
    pub fn holds(&self, hash: &[u8; 32]) -> bool {
        self.actions
            .iter()
            .any(|a| action_hash(a.service, a.method, &a.rawData) == *hash)
    }
}

/// What the registry's menu shows of an account for a person: the
/// registry's own type, the answer of `roleInfo`.
pub use roles::RoleInfo;

/// Whether `actions` are something a motion may hold for `account`.
/// Why not, in words.
pub fn check_actions(account: AccountNumber, actions: &[Action]) -> Result<(), &'static str> {
    if actions.is_empty() {
        return Err("a motion has at least one action");
    }
    if actions.len() > MAX_ACTIONS {
        return Err("too many actions");
    }
    if actions.iter().map(|a| a.rawData.len()).sum::<usize>() > MAX_ACTION_BYTES {
        return Err("the actions are too large");
    }
    if actions.iter().any(|a| a.sender != account) {
        return Err("a motion's actions are sent by the union");
    }
    Ok(())
}

pub mod events;

#[psibase::service_tables]
pub mod tables {
    use psibase::*;

    /// One member and the votes it holds.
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
        pub account: AccountNumber,
        pub votes: u32,
    }

    #[table(name = "UnionTable", index = 0)]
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
    pub struct Union {
        #[primary_key]
        pub account: AccountNumber,
        pub members: Vec<Member>,
        /// How long a motion is open for voting, in seconds.
        pub period: u32,
        /// How many times the union was set, and when last (seconds).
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
    pub struct Vote {
        pub member: AccountNumber,
        pub yes: bool,
        /// Block time, seconds.
        pub when: u32,
    }

    #[table(name = "MotionTable", index = 1)]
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
    pub struct Motion {
        #[primary_key]
        pub id: u64,
        /// The union.
        pub account: AccountNumber,
        pub proposer: AccountNumber,
        pub title: String,
        /// Sent as they are; each one's sender is the union.
        pub actions: Vec<Action>,
        /// As cast. What they weigh is decided when they are counted.
        pub votes: Vec<Vote>,
        /// Block times, seconds. From `closes` it can no longer be voted
        /// on or carried out.
        pub opened: u32,
        pub closes: u32,
        /// 0 open, 1 executed, 2 expired, 3 withdrawn.
        pub state: u8,
        /// When it ended (0 while open).
        pub ended: u32,
    }
    impl Motion {
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }
    }

    /// The unions an account is a member of: what `union.members` says,
    /// by member. Kept by `setUnion`.
    #[table(name = "MembershipTable", index = 3)]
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
    pub struct Membership {
        pub member: AccountNumber,
        pub account: AccountNumber,
    }
    impl Membership {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.member, self.account)
        }
    }

    #[table(name = "NextIdTable", index = 2)]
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

/// Reads that the service and its query service share.
pub mod read {
    use crate::tables::*;
    use crate::*;
    use psibase::services::accounts;
    use psibase::{ServiceWrapper, Table};

    pub fn union(account: AccountNumber) -> Option<Union> {
        UnionTable::with_service(SERVICE)
            .get_index_pk()
            .get(&account)
    }

    /// Whether `account` has selected this service.
    pub fn in_force(account: AccountNumber) -> bool {
        accounts::Wrapper::call().exists(account)
            && accounts::Wrapper::call().getAuthOf(account) == SERVICE
    }

    /// The union of an account this service controls now.
    pub fn governing(account: AccountNumber) -> Option<Union> {
        union(account).filter(|_| in_force(account))
    }

    pub fn motion(id: u64) -> Option<Motion> {
        MotionTable::with_service(SERVICE).get_index_pk().get(&id)
    }

    /// Every motion kept for `account`, the oldest first: at most
    /// `MAX_OPEN` open and `MAX_PAST` ended.
    pub fn motions_of(account: AccountNumber) -> Vec<Motion> {
        MotionTable::with_service(SERVICE)
            .get_index_by_account()
            .range((account, 0)..=(account, u64::MAX))
            .collect()
    }

    /// The unions that list `member`, governed now or not (at most
    /// `most`).
    pub fn unions_of(member: AccountNumber, most: usize) -> Vec<AccountNumber> {
        MembershipTable::with_service(SERVICE)
            .get_index_pk()
            .range((member, AccountNumber::MIN)..=(member, AccountNumber::MAX))
            .take(most)
            .map(|row| row.account)
            .collect()
    }

    /// What the registry is told of `account` for `member`, as
    /// `(waiting, ready)`. `waiting`: the motions `member` can still
    /// vote on: open, in their voting period, not yet passed, and not
    /// voted on by it. `ready`: the motions that passed and only wait to
    /// be carried out (open, in their voting period). Both are none for
    /// an account this service does not govern, and for anybody who is
    /// not a member of it.
    pub fn counts(member: AccountNumber, account: AccountNumber, now: u32) -> (u32, u32) {
        let Some(union) = governing(account) else {
            return (0, 0);
        };
        if union.votes_of(member).is_none() {
            return (0, 0);
        }
        let (mut waiting, mut ready) = (0, 0);
        for motion in motions_of(account) {
            if !motion.is_open(now) {
                continue;
            }
            if tally(&union, &motion).passed() {
                ready += 1;
            } else if !motion.votes.iter().any(|v| v.member == member) {
                waiting += 1;
            }
        }
        (waiting, ready)
    }

    /// Whether `account` has a motion that could be carried out now.
    pub fn has_passed_motion(union: &Union, now: u32) -> bool {
        motions_of(union.account)
            .iter()
            .any(|m| m.is_open(now) && tally(union, m).passed())
    }
}

// (`recursive`: a motion's action may be one of this service's own, sent
// by the union: `setUnion`, or the union's vote in another union. A
// motion is marked executed and stored before its actions run; no action
// keeps a row in memory across a call it makes.)
#[psibase::service(name = "union-vote", recursive = true, tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::*;
    use psibase::services::transact::auth_interface::READ_ONLY_FLAG;
    use psibase::services::transact::ServiceMethod;
    use psibase::services::{accounts, transact};
    use psibase::*;

    const NOT_MEMBER: &str = "not authorized: only a member of the union";
    const NO_MOTION: &str = "no such motion";
    const CLOSED: &str = "the motion is closed";
    const NOT_UNION: &str = "account is not governed by union-vote";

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

    fn governing(account: AccountNumber) -> Union {
        match read::governing(account) {
            Some(union) => union,
            None => abort_message(NOT_UNION),
        }
    }

    fn motion(id: u64) -> Motion {
        match read::motion(id) {
            Some(motion) => motion,
            None => abort_message(NO_MOTION),
        }
    }

    /// Tells the registry who may act as `account` now: every member, at
    /// the level approve. Only while this service is the account's.
    /// Answers who the registry had been told before, if that is not the
    /// same people: None where nothing was told (the service is not the
    /// account's) or nobody was added or removed.
    fn publish(union: &Union) -> Option<Vec<AccountNumber>> {
        if !read::in_force(union.account) {
            return None;
        }
        let before: Vec<AccountNumber> = roles::Wrapper::call()
            .set(
                union.account,
                union
                    .members
                    .iter()
                    .map(|m| roles::Grant {
                        user: m.account,
                        level: roles::APPROVE,
                    })
                    .collect(),
            )
            .into_iter()
            .map(|grant| grant.user)
            .collect();
        let same = before.len() == union.members.len()
            && union.members.iter().all(|m| before.contains(&m.account));
        (!same).then_some(before)
    }

    /// Says that the members of `union`, or their votes, changed: to the
    /// account, its members now and those before.
    fn tell_members_changed(union: &Union, before: &[AccountNumber]) {
        let after: Vec<u64> = union.members.iter().map(|m| m.account.value).collect();
        let before: Vec<u64> = before.iter().map(|a| a.value).collect();
        events::emit_members_changed(
            union.account,
            events::readers(union.account.value, &after, &before),
        );
    }

    /// Who is told of a motion of `union`: its members now, and its account.
    fn motion_readers(union: &Union) -> Vec<u64> {
        let members: Vec<u64> = union.members.iter().map(|m| m.account.value).collect();
        events::motion_readers(union.account.value, &members)
    }

    /// Marks `motion` ended and stores it; erases the oldest ended
    /// motions of its union beyond `MAX_PAST`; and says so to `readers`.
    fn end(mut motion: Motion, state: u8, readers: Vec<u64>) {
        motion.state = state;
        motion.ended = now();
        let table = MotionTable::read_write();
        table.put(&motion).unwrap();
        let past: Vec<Motion> = read::motions_of(motion.account)
            .into_iter()
            .filter(|m| m.state != OPEN)
            .collect();
        let mut forgotten = Vec::new();
        if past.len() > MAX_PAST {
            for old in &past[..past.len() - MAX_PAST] {
                table.erase(&old.id);
                if forgotten.len() < events::MAX_FORGOTTEN {
                    forgotten.push(old.id);
                }
            }
        }
        events::emit_motion(
            events::MOTION_ENDED,
            &events::MotionEnded {
                id: motion.id,
                account: motion.account,
                state,
                ended: motion.ended,
                forgotten: psio::pssz::BoundedList(forgotten),
            },
            readers,
        );
    }

    // ---- the union ---------------------------------------------------------

    /// Sets the members of `account`, the votes each holds, and how long
    /// a motion is open for voting (seconds).
    ///
    /// Sent by the account itself. An account not yet under this service
    /// sets its union first, then selects the service
    /// (`accounts::setAuthServ`), then `refresh`. Once it is under this
    /// service the account sends nothing but what a motion holds: so this
    /// is then an action of a motion that passed.
    #[action]
    fn setUnion(account: AccountNumber, members: Vec<Member>, period: u32) {
        check(
            get_sender() == account,
            "a union is changed by the union itself",
        );
        check(!members.is_empty(), "a union has at least one member");
        check(members.len() <= MAX_MEMBERS, "too many members");
        for (i, member) in members.iter().enumerate() {
            check(
                member.account != account,
                "a union is not a member of itself",
            );
            check(
                (1..=MAX_VOTES).contains(&member.votes),
                "a member holds from 1 to 1000000 votes",
            );
            check(
                !members[..i].iter().any(|m| m.account == member.account),
                "a member is named twice",
            );
            if !accounts::Wrapper::call().exists(member.account) {
                abort_message(&format!("member {} does not exist", member.account));
            }
        }
        check(
            (MIN_PERIOD..=MAX_PERIOD).contains(&period),
            "the voting period is from one minute to 30 days",
        );
        let before = read::union(account);
        let memberships = MembershipTable::read_write();
        for old in before.iter().flat_map(|u| &u.members) {
            memberships.erase(&(old.account, account));
        }
        for member in &members {
            memberships
                .put(&Membership {
                    member: member.account,
                    account,
                })
                .unwrap();
        }
        let before_members: Vec<Member> = before.as_ref().map_or(Vec::new(), |u| u.members.clone());
        let union = Union {
            account,
            members,
            period,
            changes: before.map_or(0, |u| u.changes) + 1,
            changed: now(),
        };
        UnionTable::read_write().put(&union).unwrap();
        let told = publish(&union);
        // Told once, where a member came or went or a member's votes
        // changed (a new voting period alone is no change of members), or
        // where the registry had been told other people.
        let was: Vec<AccountNumber> = before_members.iter().map(|m| m.account).collect();
        if before_members != union.members || told.is_some() {
            let mut before = was;
            before.extend(told.into_iter().flatten());
            tell_members_changed(&union, &before);
        }
        // Approvals given elsewhere under the old members are void. (Does
        // nothing unless this service is the account's.)
        accounts::Wrapper::call().incAuthSeq(account);
    }

    /// Tells the registry again who the members of `account` are.
    /// Anybody may. For the account that has just selected this service
    /// (its union was set before, when nothing could be told).
    #[action]
    fn refresh(account: AccountNumber) {
        let union = governing(account);
        // Where the registry had been told other people (the account has
        // just come under this service), who may act as it changed.
        if let Some(before) = publish(&union) {
            tell_members_changed(&union, &before);
        }
    }

    // ---- what transact and accounts require of an auth service -----------

    /// Whether the transaction that runs is exactly the carrying out of
    /// a motion of `union` that has passed: one action,
    /// `union -> union-vote::execute(id)`.
    fn is_execute_of_passed(union: &Union, flags: u32) -> bool {
        let now = now();
        if !transact::Wrapper::call().isTransaction() {
            // THE NODE'S CHECK BEFORE IT RUNS A TRANSACTION
            // (`transact::checkFirstAuth`): no transaction runs yet, so
            // which motion is meant cannot be read. It is let in when the
            // union has a motion that could be carried out now; what is
            // let in is checked exactly, here again, when it runs.
            return flags & READ_ONLY_FLAG != 0 && read::has_passed_motion(union, now);
        }
        let transaction = transact::Wrapper::call().getTransaction();
        let [action] = &transaction.actions[..] else {
            return false;
        };
        if action.sender != union.account
            || action.service != SERVICE
            || action.method != MethodNumber::from("execute")
        {
            return false;
        }
        let Ok(args) = psio::from_pssz::<crate::action_structs::execute>(&action.rawData) else {
            return false;
        };
        read::motion(args.id).is_some_and(|motion| {
            motion.account == union.account && motion.is_open(now) && tally(union, &motion).passed()
        })
    }

    /// Yes only for the union's own carrying out of a motion that has
    /// passed (it needs no signature). No to everything else, whatever
    /// `claims` there are: a member's key is worth a vote, not the
    /// union's hand.
    #[action]
    #[allow(unused_variables)]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
    ) -> bool {
        let Some(union) = read::union(sender) else {
            abort_message("sender has no union in union-vote")
        };
        action.service == SERVICE
            && action.method == MethodNumber::from("execute")
            && is_execute_of_passed(&union, flags)
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(
            read::union(user).is_some(),
            "account has no union in union-vote: setUnion first",
        );
    }

    /// Nobody: no account stands in for the union.
    #[action]
    #[allow(unused_variables)]
    fn getDlgsSys(sender: AccountNumber, method: Option<ServiceMethod>) -> Vec<AccountNumber> {
        Vec::new()
    }

    /// No: no set of accounts stands in for a motion.
    #[action]
    #[allow(unused_variables)]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        false
    }

    #[action]
    #[allow(unused_variables)]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        false
    }

    // ---- motions -----------------------------------------------------------

    /// Opens a motion at the union `account`: `actions`, to be sent as
    /// the union once the motion has passed, under a title the members
    /// are shown. Sent by a member, as itself. It is open for the
    /// union's voting period. With `voteYes` the member's yes is cast in
    /// the same action; otherwise opening a motion is not a vote.
    /// Returns the motion's number.
    #[action]
    fn propose(account: AccountNumber, title: String, actions: Vec<Action>, voteYes: bool) -> u64 {
        let sender = get_sender();
        let union = governing(account);
        check(union.votes_of(sender).is_some(), NOT_MEMBER);
        check(!title.trim().is_empty(), "a motion has a title");
        check(title.len() <= MAX_TITLE_BYTES, "the title is too long");
        if let Err(why) = check_actions(account, &actions) {
            abort_message(why);
        }
        let now = now();
        // Motions of this union whose period has ended make room.
        let mut open = 0;
        for old in read::motions_of(account) {
            if old.state != OPEN {
                continue;
            }
            if now >= old.closes {
                end(old, EXPIRED, motion_readers(&union));
            } else {
                open += 1;
            }
        }
        check(open < MAX_OPEN, "the union has too many open motions");

        let ids = NextIdTable::read_write();
        let id = ids.get_index_pk().get(&()).map_or(1, |row| row.next);
        ids.put(&NextId { next: id + 1 }).unwrap();

        let votes = if voteYes {
            vec![Vote {
                member: sender,
                yes: true,
                when: now,
            }]
        } else {
            Vec::new()
        };
        let motion = Motion {
            id,
            account,
            proposer: sender,
            title,
            actions,
            votes,
            opened: now,
            closes: now + union.period,
            state: OPEN,
            ended: 0,
        };
        MotionTable::read_write().put(&motion).unwrap();
        events::emit_motion(
            events::MOTION_OPENED,
            &events::MotionOpened {
                id,
                account,
                proposer: sender,
                title: psio::pssz::BoundedString(motion.title.clone()),
                opened: motion.opened,
                closes: motion.closes,
                voted_yes: voteYes,
                votes: if voteYes {
                    union.votes_of(sender).unwrap_or(0)
                } else {
                    0
                },
                passed: tally(&union, &motion).passed(),
            },
            motion_readers(&union),
        );
        id
    }

    /// The sender, a member of the motion's union, votes yes or no, as
    /// itself, once. Returns whether the motion has now passed: then
    /// anybody may send `execute`.
    #[action]
    fn vote(id: u64, yes: bool) -> bool {
        let sender = get_sender();
        let mut motion = motion(id);
        let now = now();
        check(motion.is_open(now), CLOSED);
        let union = governing(motion.account);
        check(union.votes_of(sender).is_some(), NOT_MEMBER);
        check(
            !motion.votes.iter().any(|v| v.member == sender),
            "already voted",
        );
        motion.votes.push(Vote {
            member: sender,
            yes,
            when: now,
        });
        MotionTable::read_write().put(&motion).unwrap();
        let count = tally(&union, &motion);
        events::emit_motion(
            events::VOTED,
            &events::Voted {
                id,
                account: motion.account,
                member: sender,
                yes,
                votes: union.votes_of(sender).unwrap_or(0),
                when: now,
                passed: count.passed(),
                cannot_pass: count.cannot_pass(),
            },
            motion_readers(&union),
        );
        count.passed()
    }

    /// Carries out a motion that has passed: sends its actions as the
    /// union, in order. Anybody may send it. Sent by the union itself,
    /// as the one action of a transaction with no signature, the union
    /// is billed. Aborts unless the motion is open, within its voting
    /// period, and more than half of all the union's votes said yes. If
    /// one of its actions aborts, so does this, and the motion stays as
    /// it was.
    #[action]
    fn execute(id: u64) {
        let motion = motion(id);
        check(motion.is_open(now()), CLOSED);
        let union = governing(motion.account);
        let count = tally(&union, &motion);
        if !count.passed() {
            abort_message(&format!(
                "the motion has not passed: {} of {} votes said yes, {} are needed",
                count.yes,
                count.total,
                count.needed()
            ));
        }
        let actions = motion.actions.clone();
        end(motion, EXECUTED, motion_readers(&union));
        // This service is the union's auth service: transact asks
        // nothing more for an action the union sends.
        for action in actions {
            transact::Wrapper::call().runAs(action, Vec::new());
        }
    }

    /// Closes a motion that was not carried out: after its voting period
    /// anybody may (it is kept as expired); before, only its proposer
    /// (withdrawn).
    #[action]
    fn close(id: u64) {
        let motion = motion(id);
        check(motion.state == OPEN, CLOSED);
        // (Told to the members the account has now, whether or not this service still governs it.)
        let readers = match read::union(motion.account) {
            Some(union) => motion_readers(&union),
            None => vec![motion.account.value],
        };
        if now() >= motion.closes {
            end(motion, EXPIRED, readers);
        } else {
            check(
                get_sender() == motion.proposer,
                "not authorized: a motion still open is closed only by its proposer",
            );
            end(motion, WITHDRAWN, readers);
        }
    }

    /// What the registry's menu shows of `role` for `person`: whether
    /// the account is public (never: public means anyone signed in
    /// sees everything a member with View sees, in every app, and this
    /// service has no such setting. That a union's members, votes and
    /// motions are answered to anybody by this service's own queries
    /// does not make the account public); how many of its motions the person can still
    /// vote on (`waiting`); and how many passed and only wait to be
    /// carried out (`ready`: told to every member). The registry's
    /// contract (`roles::RoleInfo`; this service says that it answers,
    /// `roles::informs`, as its package is installed): answered to the
    /// person and to the registry's query service (`roles+1`), anybody
    /// else is refused. Those two are never refused: an account that is
    /// not a union answers `{false, 0, 0}`, and somebody who is not a
    /// member is told no motions.
    #[action]
    fn roleInfo(role: AccountNumber, person: AccountNumber) -> RoleInfo {
        let sender = get_sender();
        check(
            sender == person || sender == roles::QUERY_SERVICE,
            "not authorized: a person is answered about itself",
        );
        let (waiting, ready) = read::counts(person, role, now());
        RoleInfo {
            public: false,
            waiting,
            ready,
        }
    }
}

#[cfg(test)]
mod tests;
