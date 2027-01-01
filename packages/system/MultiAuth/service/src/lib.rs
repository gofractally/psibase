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
//!   too). THE SEND IS THE ACTION `sendPreApproved(id)`: it aborts unless
//!   that proposal has the approvals it needs, otherwise erases it and
//!   runs its actions as the account. THE AUTHORITY IS THE APPROVALS,
//!   whoever sends it. TWO MAY SEND IT, and nobody else:
//!   - THE ACCOUNT ITSELF, FIRST: a separate transaction with no
//!     signature whose one action is
//!     `account -> auth-multi::sendPreApproved(id)`. The account is the
//!     first sender, so the account is billed. Anybody may push it.
//!   - A MEMBER WHO MAY PROPOSE OR APPROVE, where the account cannot pay
//!     (it has no fuel): `member -> auth-multi::sendPreApproved(id)`, in a
//!     transaction of the member's own, signed and billed like any other
//!     of theirs. Whether or not it approved (a member that is itself an
//!     account sends by a proposal of its own). The member brings no
//!     authority and gets none. A View member and somebody who is no
//!     member are refused: they do not pick the moment an account acts.
//!
//!   A MEMBER'S SEND IS ALONE: nobody puts actions of their own around
//!   the account's in one transaction, which would be something the
//!   member gets (where what was approved moves a price, a sure gain
//!   taken from it). It is accepted in two shapes and no other:
//!   - the transaction's actions are exactly one,
//!     `member -> auth-multi::sendPreApproved(id)`. An action before it
//!     or after it, another send, and the same send made from inside
//!     another action (a service's code, the member's own included)
//!     are refused, whole;
//!   - for a member that is itself an account under this service: this
//!     service is running a proposal of that member's whose actions are
//!     exactly one, `member -> auth-multi::sendPreApproved(id)`, and the
//!     send of THAT proposal was alone in the same way (the member's own
//!     unsigned send, a transaction of one action, or again the one
//!     action of such a proposal). So a member account does not wrap it
//!     either: not with other actions in the proposal that sends, and
//!     not with other actions around the send of that proposal.
//!
//!   The account's own send has no such rule: what is around it in a
//!   transaction of the account is the account's own, by its own
//!   approvals or its members' keys.
//!
//!   A send that aborts leaves the proposal and its approvals as they
//!   were (and nothing else of its transaction is applied); they expire
//!   with the proposal.
//! - directly: a transaction sent as the account, carrying claims (keys)
//!   that satisfy enough Approve members. A key member is satisfied by
//!   its own claim. An account member is satisfied by one claim its own
//!   auth service accepts for it. EACH CLAIM COUNTS FOR ONE MEMBER: a key
//!   two members share does not count twice. (ON THIS PATH ONE KEY IS ONE
//!   MEMBER, WHATEVER HASHES IT IS CLAIMED UNDER: the claims are taken
//!   key by key. A member is still met only by its own whole claim, the
//!   hash and the key's bytes. So a claim carried twice, and one key under
//!   two hashes that are each another member's stored claim, are one
//!   approval.)
//!   ONE KEY IS ONE KEY IN EITHER OF ITS FORMS, here and wherever this
//!   service tells keys apart: a key with its point compressed and the
//!   same key with it uncompressed are compared in the one form
//!   (`psibase::compressed_key`). A record keeps the bytes it was given.
//!
//!   AT A NODE'S GATEWAY THE REQUEST'S SIGN-IN IS ONE MORE THING A MEMBER
//!   CAN BE MET BY, AND IT IS ONE MEMBER, AS A KEY IS. Where the question
//!   carries the gateway's bit and a sign-in, a member that is an account
//!   is asked about for that sign-in with NO claim; for a key it is asked
//!   about with that key's claim and NO sign-in. So an account that is
//!   left to its host (`auth-any` with host data) is met there by its own
//!   sign-in, with no key at all, and never by a key; and one sign-in is
//!   one approval, whatever accounts it stands behind. With no bit (a
//!   block, a transaction received from another node) there is no sign-in
//!   to pair with, whatever the question names (`claims_meet`).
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
//! WHILE A MEMBER'S SEND RUNS A PROPOSAL'S ACTIONS, THE KEYS OF ITS
//! TRANSACTION ARE THE MEMBER'S AND NOBODY ELSE'S: they are not read for
//! the control rule of anything the account then does in this service
//! (`transaction_claims`). What a proposal does never depends on who paid
//! for its send.
//!
//! APPROVALS OF A PROPOSAL ARE COUNTED BY SEAT, NOT BY KEY. A seat is one
//! Approve member that is an account. An approval is the explicit act of
//! one seat: `approve(id)` sent as that member, and what `propose`
//! records for a proposer that may approve. It reaches this service by
//! whatever route the member's own auth service allows (a transaction of
//! the member's own; a proposal of its own, for a member that is itself
//! an account of this service; its owner, for an account under
//! `auth-delg`), and this service asks nothing more of it: no claim is
//! read, no key is kept. (Three routes do not ask the member's auth
//! service: `transact::runAs` runs an action as the member when the
//! member's BASE ACCOUNT asks, where the member is a sub-account, and
//! when a CONSENT IS IN FORCE for that method, the `allowedActions` of a
//! `runAs` that is still running as the member; and a service with the
//! PRIVILEGE calls as any sender. Those are the chain's rules, not this
//! service's, and an approval that comes by them is the member's seat
//! like any other.) It counts for that seat and for no other, and a seat
//! approves once: `approvals_of` is the number of seats that have
//! approved and are approvers now.
//!
//! So ONE KEY THAT STANDS BEHIND TWO MEMBER ACCOUNTS IS TWO APPROVALS OF
//! A PROPOSAL, one given as each (the same person in two capacities).
//! That is so only on a proposal: on the direct path the same key is one
//! member, above. An account whose members each have a key of their own
//! is not affected. Whoever signs and pays for a send is no approver by
//! it. (The rule and whose words it is: doc/consensus/claims-build.md,
//! 3.3.)
//!
//! BY THIS SERVICE'S ANSWERS, AN ACCOUNT THAT NEEDS TWO OR MORE IS ACTED
//! FOR IN THOSE TWO WAYS, BY ITS OWN PROPOSAL OR BY ITS OWN TRANSACTION
//! WITH ENOUGH KEYS, AND NOT BY A WALK. `transact::runAs` and the
//! staged-transaction service act for an account on the word of its
//! members, whom they find by a walk of who stands behind whom
//! (`getDlgsSys`, `isAuthSys`). FROM A WALK THIS SERVICE COUNTS AT MOST ONE
//! SEAT: `isAuthSys` says yes for one member where the number asked is one,
//! and never where it is two or more. A walk cannot tell two acts of two
//! people from one act of one person behind two members: an account one
//! member owns is found behind that member's one signature. `isRejectSys`
//! by the same rule: one seat, only where a member that is an account and
//! may approve rejected, weighed against every approving seat, keys
//! included; and THE ACCOUNT'S OWN WORD REJECTS, whatever the method. A
//! question with NO METHOD NAMED asks about every action: the larger of the
//! two numbers, and the account's own word is no acceptance of it (its own
//! rejection is taken, as always). (Transact asks this service nothing
//! where the account itself asks it to run an action, or the base account
//! of a SUB-ACCOUNT, and a service with the PRIVILEGE calls as any sender:
//! the chain's rules, for the account as for a member, above.)
//!
//! A MEMBER'S KEY IS A CLAIM BY THE HASH OF ITS CHECKER'S CODE
//! (doc/consensus/claims-build.md, 3.3 and H.6), in the action and in the
//! record alike: its 32 bytes are the hash of the code that checks the
//! key, never a checker account's number. A transaction's claim counts
//! for the key where the two are equal.
//!
//! - A key that comes into a record (`setRecord`; `setDefiner` giving the
//!   members back) and is in the stored record already, with the same 32
//!   bytes and the same key, is KEPT AS IT IS, whatever its checker's
//!   account holds by then.
//! - Any other key is NEW: it must be of a type the table of verifiers
//!   knows and name the code that a verifier allowed for that type holds
//!   now, and this service then holds that code at `setcode`, so the key
//!   goes on being checked by it whatever the verifier's account is given
//!   later (`settle_keys`). The service never lets go of code it holds.
//! - A key in a DEFINER's answer was never settled here: it counts only
//!   while its hash is that of the code a verifier allowed for its type
//!   holds (`claims_meet`).
//! - A LIST OF MEMBERS NEVER HOLDS ONE KEY TWICE: no two members that are
//!   keys have the same key, whatever code each names and in whichever of
//!   its forms each has it. (A claim is a hash and a key's bytes: one key
//!   under two hashes, or in its two forms, would be two claims, and its
//!   one holder two approvals.) Such a list is refused as a record
//!   (`validate`). A DEFINER's answer is taken as it is and may be one:
//!   THE KEY THEN COUNTS ONCE, FOR ONE MEMBER, and the account goes on by
//!   its other keys (`claims_meet`); given back to the record, each key
//!   stays once (`each_key_once`).
//!
//! CONTROL. Changing the record (`setRecord`, `setDefiner`), the
//! account's auth service (`accounts::setAuthServ`), which of its
//! sub-accounts acts as it (`accounts::setActAs`), taking an owner
//! (`accounts::claimOwner`, whose key then changes the auth service by
//! `transact::asOwner`) or anything sent through `transact::runAs` needs
//! the record's control rule: `control` approvals, at least as many as a
//! send needs.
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
//! MEMBERS ARE INVITED AND ACCEPT. NO ACCOUNT BECOMES A MEMBER WITHOUT
//! ACCEPTING. An account made here (`newAccount`) has its maker as its
//! only member; everybody else it names is INVITED (`Invitation`) and is
//! no member until it accepts (`acceptInvite`): it counts toward nothing,
//! the registry is not told of it, and the account is not among its
//! accounts. The same for the members an account adds later
//! (`inviteMembers`, a change of control). The approvals the account was
//! ASKED to need hold only as far as accepted approvers allow
//! (`auth_multi_core::numbers_in_force`): the record's numbers are always
//! the ones in force, and are raised toward what was asked each time
//! somebody accepts.
//!
//! `setRecord` adds no account: every account its new list names must be
//! a member of the stored record already (it may leave members out,
//! change their levels, and add or remove keys), or it aborts with
//! "<name> is not a member: invite them". The one way an account is a
//! member without having accepted here is a DEFINER, whose answer is
//! taken as it is.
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
/// The most claims of a transaction the direct path looks at.
pub const MAX_CLAIMS: usize = 8;

/// The most invites one account may have open; members and
/// open invites together are at most `MAX_MEMBERS`.
pub const MAX_INVITES: usize = MAX_MEMBERS - 1;
/// The most invites one answer about a person lists.
pub const MAX_INVITES_TO: usize = 64;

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
    psibase::sha256(&bytes).into()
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
pub fn is_control(service: AccountNumber, method: MethodNumber) -> bool {
    service.value != 0 && method.value != 0 && is_control_pattern(service, method)
}

/// The same for what `isAuthSys` and `isRejectSys` are asked about, which
/// may be a PATTERN (a consent: the allowedActions of transact::runAs), in
/// which no service is any service and no method any method. A pattern
/// that can match a control action is one (gofractally/psibase#2666).
/// (`checkAuthSys` is asked about an action that is sent, or, for a login,
/// about no action at all: that is not a pattern.)
///
/// THE RECORD ANOTHER AUTH SERVICE WILL GO BY IS KEPT FOR CONTROL
/// (gofractally/psibase#3661). THE RULE: an action by which an auth
/// service takes or replaces, on the sender's word alone, the record it
/// will go by for an account that is not under it, is a control action in
/// every other auth service's list. An action that asks a key of the
/// record already in wait is not. On this list by it: `auth-sig`'s
/// `setKeys` (the keys), `auth-dyn`'s `set_mgmt` (the manager) and, from
/// before, `auth-delg`'s `setOwner` (the owner). With the approvals of a
/// send alone, each would write who has the account from the moment it is
/// moved there by a `setAuthServ` that does not write that record in the
/// same transaction.
///
/// NOT ON IT, by the rule's second sentence: the seven other actions of
/// `auth-sig` that change the sender's own record (`setActive`,
/// `requestOwnerChange`, `requestPartnerChange`, `requestDelays`, `pause`,
/// `freeze`, `proposeRecovery`). None of them asks that the account is
/// under `auth-sig`, and each asks an owner key of the record in wait
/// among the claims of its transaction. With `setKeys` kept for control, a
/// record in wait is made by the account's control, and from then on its
/// own owner key guards it. NOT ON IT either: `auth-any`'s `setHost`. The
/// rule is about a record that decides, in a block, whom the account
/// answers to, and `auth-any`'s bytes decide nothing there.
///
/// (A record in wait has a second maker: the one an account left at a
/// service when it went to another. A move back puts it in force again
/// with nothing more asked at that service; the move is `setAuthServ`,
/// which is on this list.)
///
/// THE LIST GOES BY SERVICE AND METHOD, and does not read whose record an
/// action writes. So a shared account that is the manager of ANOTHER
/// account needs the approvals of a change of control to send `set_mgmt`
/// for it, as one that is another account's definer needs them for
/// `setDefiner`: handing on who decides for another account is an act of
/// control for a definer or a manager too.
///
/// NOR DOES IT READ AS WHOM AN ACTION IS SENT: it is this service's answer
/// wherever it is asked about its account, and on four roads that is about
/// an action sent as ANOTHER account: (a) a shared account's own
/// transaction, signed with its members' keys, is put to the auth service
/// of each member that is an account, one key at a time (`claims_meet`);
/// (b) a member so asked may itself be a shared account; (c) what an
/// account under `auth-delg` sends is put to its owner's auth service;
/// (d) what is sent as an account under the producers service is put to
/// each producer's auth service. On (b), (c) and (d) the member, the owner
/// or the producer that is a shared account is asked its `control` number
/// for an action of this list, as it always was for `setAuthServ`; and on
/// (b), where one key is one approver, a member with `control` 2 or more
/// is not met by a key for `auth-sig`'s `setKeys` or `auth-dyn`'s
/// `set_mgmt`. (On (a) a member under `auth-sig` answers by that service's
/// list: by its owner key alone for this service's `setRecord` and
/// `setDefiner`, and by its active key too for `inviteMembers`.)
///
/// THE LIST BINDS WHO MANAGES AN ACCOUNT: its approvals, and a sub-account
/// that acts as it. IT DOES NOT BIND THE ACCOUNT'S OWNER: the key the
/// accounts service keeps for an account that has one
/// (`accounts::ownerOf`; no member of the record kept here). The owner's
/// entry, `transact::asOwner`, runs an action as the account on that
/// key's word. For an action of a transaction that is `asOwner`, the
/// check of its sender (`check_auth` in
/// `packages/system/Transact/service-rs/src/state.rs`) asks
/// `accounts::ownerAuth` with the transaction's claims, and asks no auth
/// service. So this service is not asked about what an owner sends
/// through the entry, an action of this list or any other. What an
/// action asks by itself when it runs, it asks there too. And taking an
/// owner (`accounts::claimOwner`) is on the list: the approvals of a send
/// give the account none.
///
/// THE LIST IS READ BY THE TESTS, and by the test that holds the page's
/// copy to it (`../plugin/tests/control_list.rs`), between the two lines
/// that mark it: a clause a service, and the names of its actions in
/// quotes. A name that is added here needs its case there.
pub fn is_control_pattern(service: AccountNumber, method: MethodNumber) -> bool {
    use psibase::services::{accounts, auth_dyn, auth_sig, transact};
    if service.value == 0 {
        return true;
    }
    let is = |name: &str| method.value == 0 || method == MethodNumber::from(name);
    // control list: begin
    (service == SERVICE && (is("setRecord") || is("setDefiner") || is("inviteMembers")))
        || (service == accounts::SERVICE
            && (is("setAuthServ") || is("setActAs") || is("claimOwner")))
        || (service == transact::SERVICE && is("runAs"))
        // (Who owns an account under auth-delg: sent as an account this
        // one owns, it is put to this account.)
        || (service == psibase::services::auth_delegate::SERVICE && is("setOwner"))
        || (service == auth_sig::SERVICE && is("setKeys"))
        || (service == auth_dyn::SERVICE && is("set_mgmt"))
    // control list: end
}

pub use roles::RoleInfo;

/// One person a new account invites.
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
pub struct Invited {
    pub person: AccountNumber,
    /// 1 view, 2 propose, 3 approve.
    pub level: u8,
}

/// One person an account invites (`inviteMembers`).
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
pub struct Invite {
    pub person: AccountNumber,
    /// 1 view, 2 propose, 3 approve.
    pub level: u8,
    pub label: String,
}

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

/// Whether the accounts service holds `account`: it decides for the
/// account itself then, and says no.
fn is_held(account: AccountNumber) -> bool {
    use psibase::services::accounts;
    use psibase::ServiceWrapper;
    accounts::Wrapper::call().decider(account) == accounts::SERVICE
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

    /// How many approvals `proposal` has that count now: BY SEAT, the
    /// Approve members that are accounts and have approved, each once.
    /// Whatever key stood behind an approval is not looked at: one key
    /// behind two seats is two. THE APPROVAL OF A MEMBER THE ACCOUNTS
    /// SERVICE HOLDS (`accounts::freeze`) DOES NOT COUNT WHILE THE HOLD
    /// LASTS, whenever it was given: it stays in the proposal, and
    /// counts again once the member is released.
    pub fn approvals_of(&self, proposal: &tables::Proposal) -> usize {
        let approvers = self.approvers();
        let mut seats: Vec<AccountNumber> = Vec::new();
        for approval in &proposal.approvals {
            if approvers.contains(&approval.member)
                && !seats.contains(&approval.member)
                && !is_held(approval.member)
            {
                seats.push(approval.member);
            }
        }
        seats.len()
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
///
/// THE ANSWER IS TAKEN AS IT IS; it is not refused for what a record is
/// refused for. Where it names ONE KEY TWICE (the same claim in two
/// members; one key under two hashes, or in its two forms), THE KEY COUNTS
/// ONCE, FOR ONE MEMBER: its holder is one approval, and the account goes
/// on by its other keys (`claims_meet`). A key of the answer counts only
/// under the hash of a current checker of its type. When the members are
/// given back to the record (`setDefiner` with none), each key stays once
/// (`each_key_once`), and the list that stays is held to the rule of
/// `setRecord`.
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
        /// The claim a transaction carries for this key: the hash of the
        /// code that checks it (the 32 bytes of `verifier`) and the public
        /// key. A key is always Approve.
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

    /// One seat's approval of a proposal: the member that sent `approve`
    /// (or proposed), and when. Nothing of the key that stood behind it.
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
        /// Who ended it: the last to reject, the proposer who withdrew,
        /// the member who sent it and was billed for the send; for an
        /// expiry and for the account's own send, nobody (0).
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

    /// AN INVITE NOT YET ACCEPTED: `person` may become a
    /// member of `account` at `level` by accepting. Until then it is no
    /// member. Erased when accepted, declined or withdrawn.
    #[table(name = "InviteTable", index = 6)]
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
    pub struct Invitation {
        pub account: AccountNumber,
        pub person: AccountNumber,
        /// 1 view, 2 propose, 3 approve.
        pub level: u8,
        /// Who invited: the maker of the account, the proposer of the
        /// proposal that invited, or the account itself.
        pub by: AccountNumber,
        /// Block time, seconds.
        pub when: u32,
        pub label: String,
    }
    impl Invitation {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.person)
        }
        #[secondary_key(1)]
        fn by_person(&self) -> (AccountNumber, AccountNumber) {
            (self.person, self.account)
        }
    }

    /// The approvals `account` was ASKED to need when it was made, which
    /// its record's numbers are raised toward as people accept
    /// (`auth_multi_core::numbers_in_force`). It holds for the record as
    /// it was when this was last written (`changes`): once the record is
    /// set another way, this says nothing any more.
    #[table(name = "WantedTable", index = 7)]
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
    pub struct Wanted {
        #[primary_key]
        pub account: AccountNumber,
        pub needed: u8,
        pub control: u8,
        /// The record's `changes` this holds for.
        pub changes: u32,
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
    /// answer is taken as it is; counts that cannot be met are never met,
    /// and a key that an answer holds twice counts once, for one member
    /// (`claims_meet`).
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

    pub fn invite(account: AccountNumber, person: AccountNumber) -> Option<Invitation> {
        InviteTable::with_service(SERVICE)
            .get_index_pk()
            .get(&(account, person))
    }

    /// The open invites of `account` (at most `MAX_INVITES` exist).
    pub fn invites_of(account: AccountNumber) -> Vec<Invitation> {
        InviteTable::with_service(SERVICE)
            .get_index_pk()
            .range((account, AccountNumber::MIN)..=(account, AccountNumber::MAX))
            .take(MAX_INVITES)
            .collect()
    }

    /// The open invites made to `person`, of accounts this service still
    /// controls: the first `MAX_INVITES_TO`.
    pub fn invites_to(person: AccountNumber) -> Vec<Invitation> {
        InviteTable::with_service(SERVICE)
            .get_index_by_person()
            .range((person, AccountNumber::MIN)..=(person, AccountNumber::MAX))
            .take(MAX_INVITES_TO)
            .filter(|invite| in_force(invite.account))
            .collect()
    }

    /// The approvals a send of `record`'s account was asked to need once
    /// enough have accepted, and a change of control: what the record
    /// says where nothing more was asked, or what was asked no longer
    /// holds.
    pub fn wanted(record: &Record) -> (u8, u8) {
        WantedTable::with_service(SERVICE)
            .get_index_pk()
            .get(&record.account)
            .filter(|wanted| wanted.changes == record.changes && record.definer.is_none())
            .map_or((record.needed, record.control), |wanted| {
                (
                    wanted.needed.max(record.needed),
                    wanted.control.max(record.control),
                )
            })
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
    /// only wait to be sent, as a member of any level is told them (the
    /// account sends one, or a Propose or Approve member who pays for it;
    /// who is no member is told nothing).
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
// checkAuthSys is entered while it runs; a sent action may be one of this
// service's own, sent by the account; and CODE THAT IS NOT THE CHAIN'S OWN
// RUNS WHILE THIS SERVICE ASKS IT: a definer asked who the members are
// (`set_of`), and a member's own auth service asked about a claim
// (`claims_meet`). Either may send this service's actions meanwhile.
// SO NO ACTION WRITES BACK, CLOSES OR SENDS A ROW IT READ BEFORE SUCH A
// CALL: it reads the row again after the call and goes on from that. The
// proposal, after the definer: `approve`, `reject`, `sendPreApproved`, and
// the check that lets the account's own send in. The record, after the
// members' auth services: `setRecord`, `setDefiner`, `inviteMembers`; and
// after the definer, where `setDefiner` gives its answer back to the
// record. Where the proposal was closed meanwhile, `approve` and `reject`
// do nothing more and return: it stays closed. A SEND IS REFUSED (`no such
// proposal`), AND A REFUSAL ENDS THE TRANSACTION: what the definer's code
// did in it is undone with it, so the proposal is open again as it was
// before the send, and nothing of it was sent. The other calls an
// action makes are to the chain's own services (`accounts`, `transact`,
// `setcode`, the registry, events), which run nobody's code but the
// actions of the proposal that is sent, and A PROPOSAL IS ERASED BEFORE
// ITS ACTIONS RUN. What such an action finds here is what anybody's action
// finds: the proposal that is being sent is gone, another needs its own
// approvals, and the keys of a member who sent it count for nothing:
// `SENDING`.)
#[psibase::service(
    name = "auth-multi",
    recursive = true,
    tables = "tables",
    ui_events = "auth_multi_core::ui::AuthMultiUi"
)]
#[allow(non_snake_case)]
pub mod service {
    use crate::events::{self, Event};
    use crate::tables::*;
    use crate::*;
    use psibase::services::transact::auth_interface::{AuthWrapper, GATEWAY_FLAG, READ_ONLY_FLAG};
    use psibase::services::transact::ServiceMethod;
    use psibase::services::{accounts, transact};
    use psibase::*;

    const NOT_APPROVER: &str = "not authorized: only a member who may approve";
    const NOT_PROPOSER: &str = "not authorized: only a member who may propose";
    const NOT_SENDER: &str = "not authorized: only a member who may propose or approve may send";
    const ONLY_VIEW: &str = "you can view this account but not act for it";
    const NOT_ALONE: &str = "a member's send must be the only action of its transaction";
    const NOT_ALONE_IN_PROPOSAL: &str =
        "a member's send must be the only action of its proposal, and that proposal sent alone";
    const NO_PROPOSAL: &str = "no such proposal";
    const EXPIRED_TEXT: &str = "proposal expired";
    const NOT_CONTROLLED: &str = "account is not controlled by auth-multi";
    const NEEDS_CONTROL: &str = "changing who controls the account needs its control rule";
    const DEFINED: &str = "only the definer of this account's members may change them";
    const NEW_KEY: &str = "a new key must name the code a verifier allowed for its type holds now";
    const KEY_TWICE: &str = "the same key is a member twice";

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
    // Who proposed it (0: none): who an invite made by it is by.
    static mut CONTROL_BY: u64 = 0;
    // How many sends BY A MEMBER are running their proposal's actions now
    // (an action of a send may be a send). While one is, the claims of
    // the transaction are that member's, who only pays for it: this
    // service reads none of them (`transaction_claims`). (The account's
    // own send is not counted: its transaction has no claim, or the
    // claims of its own members, by which it acts as it always does.)
    static mut SENDING: u32 = 0;
    // The proposals whose actions this service is running now, innermost
    // last (an action of a send may be a send): what a MEMBER'S SEND made
    // from inside one is held to (`around`).
    static mut RUNNING: Vec<Running> = Vec::new();

    struct Running {
        /// The account whose proposal it is.
        account: u64,
        /// The one send that is ALONE from inside this run: this
        /// proposal's actions are exactly one,
        /// `account -> auth-multi::sendPreApproved(that id)`, and this
        /// proposal's own send was alone. If that is the account's send
        /// as a member of another account, it is taken; if it is of a
        /// proposal of the account's own, what that one runs is alone
        /// on the same terms. None: no member's send is taken from
        /// inside this run.
        only: Option<u64>,
    }

    #[allow(static_mut_refs)]
    fn asking() -> &'static mut Vec<u64> {
        unsafe { &mut ASKING }
    }

    #[allow(static_mut_refs)]
    fn running() -> &'static mut Vec<Running> {
        unsafe { &mut RUNNING }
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

    /// The claims of the transaction that runs, the first `MAX_CLAIMS`:
    /// what an action sent in it was signed with, read for the control
    /// rule alone (`has_control`). NONE WHILE A MEMBER'S SEND RUNS A
    /// PROPOSAL'S ACTIONS: those are the account's by its approvals, and
    /// the transaction's keys are the keys of the member who sent it,
    /// which stand for no member of anything the account then does.
    fn transaction_claims() -> Vec<Claim> {
        if unsafe { SENDING } > 0 || !transact::Wrapper::call().isTransaction() {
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

    /// Whether what the question came with satisfies at least `needed`
    /// Approve members of `set`. `account` is whose set it is.
    /// `defined`: the set is a definer's answer, not the stored members.
    ///
    /// THE THINGS A MEMBER CAN BE PAIRED WITH are each KEY among `claims`
    /// and, where the question carries the gateway's bit (`GATEWAY_FLAG`
    /// in `flags`) and a sign-in (`signed_in`), that ONE sign-in. ONE
    /// THING COUNTS FOR ONE MEMBER.
    ///
    /// - A member that is a stored key is paired with a key only.
    /// - A member that is an account, against a KEY: its auth service is
    ///   asked with that key's claim alone, `flags` whole and NO sign-in.
    ///   So an account that is left to its host is never met by a key at
    ///   a node's gateway; in a block, where there is no bit, it is met
    ///   by any key as before.
    /// - A member that is an account, against the SIGN-IN: its auth
    ///   service is asked with NO claim, `flags` whole and the sign-in.
    ///   So such an account is met by its own sign-in with no key at
    ///   all, and one sign-in is one approval, whatever accounts it
    ///   stands behind.
    ///
    /// With no bit there is no sign-in to pair with, whatever `signed_in`
    /// holds: a block is applied with no gateway, and anybody may send
    /// this question as an action.
    #[allow(clippy::too_many_arguments)]
    fn claims_meet(
        account: AccountNumber,
        set: &MemberSet,
        defined: bool,
        needed: usize,
        flags: u32,
        signed_in: Option<AccountNumber>,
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
        // ONE KEY IS ONE APPROVER, WHATEVER HASHES IT IS CLAIMED UNDER AND
        // IN WHICHEVER OF ITS FORMS. The transaction's claims are taken KEY
        // BY KEY: those of the same key (`compressed_key`) are one thing a
        // member is paired with, each of them once. (Nothing refuses a
        // transaction that lists a claim twice; one key can be claimed
        // under two ids, and with its point compressed and not, each the
        // stored claim of another member. Paired claim by claim, its one
        // holder would be two approvals.)
        let mut keys: Vec<(Vec<u8>, Vec<&Claim>)> = Vec::new();
        for claim in &claims[..claims.len().min(MAX_CLAIMS)] {
            let key = compressed_key(&claim.rawData);
            match keys.iter_mut().find(|(of, _)| *of == key) {
                Some((_, of_key)) if of_key.contains(&claim) => {}
                Some((_, of_key)) => of_key.push(claim),
                None => keys.push((key, vec![claim])),
            }
        }
        // ONE SIGN-IN IS ONE APPROVER TOO: one more thing to pair with,
        // after the keys, and only where a node's gateway asks.
        let sign_in = signed_in.filter(|_| flags & GATEWAY_FLAG != 0);
        let things = keys.len() + usize::from(sign_in.is_some());
        let approvers: Vec<&Member> = set
            .members
            .iter()
            .filter(|member| member.level == APPROVE)
            .collect();
        // (no key and no sign-in to pair with: nobody is asked)
        if needed == 0 || things == 0 || approvers.len() < needed {
            return false;
        }
        // (A DEFINER'S ANSWER MAY HOLD ONE KEY TWICE: the same claim in
        // two members, one key under two hashes or in its two forms. A stored
        // record never does: `validate`. The key is one thing to pair
        // with, above: it counts once, for one of them, and the other
        // members of the answer are met as they always are.)
        stack.push(account.value);
        // What the auth service of a member that is an account says of
        // ONE thing: these claims and this sign-in, `flags` whole.
        let asked =
            |member: AccountNumber, claims: Vec<Claim>, signed_in: Option<AccountNumber>| {
                unsafe {
                    if QUESTIONS >= MAX_QUESTIONS {
                        return false;
                    }
                    QUESTIONS += 1;
                }
                if !accounts::Wrapper::call().exists(member) {
                    return false;
                }
                let auth = accounts::Wrapper::call().decider(member);
                AuthWrapper::call_to(auth).checkAuthSys(
                    flags,
                    member,
                    action.clone(),
                    claims,
                    signed_in,
                )
            };
        // Whether `claim` is this member's: ITS OWN WHOLE CLAIM, the hash
        // and the key.
        let is_of = |member: &Member, claim: &Claim| {
            if let Some(key) = &member.key {
                // The claim is the member's where the two are equal: the
                // same 32 bytes and the same key. A stored key was settled
                // when it came into the record (`settle_keys`). A definer's
                // key never was: it counts only under the hash of the code
                // a verifier allowed for its type holds now (asked for a
                // claim that equals it, not before).
                return key == claim
                    && (!defined || is_current_checker(&claim.verifier, &claim.rawData));
            }
            // A member that is an account, against a key: that key's claim
            // alone and NO sign-in. The sign-in is a thing of its own, and
            // it is not counted again behind a key.
            member
                .account
                .is_some_and(|member| asked(member, vec![claim.clone()], None))
        };
        // Whether the sign-in is this member's: a member that is an
        // account, asked with NO claim. A stored key is met by a key only.
        let signed_in_as = |member: &Member| match (member.account, &member.key) {
            (Some(member), None) => asked(member, Vec::new(), sign_in),
            _ => false,
        };
        // A member is met by a key where one of that key's claims is the
        // member's: no claim that is rightly there is dropped. The thing
        // after the keys is the sign-in.
        let met = matching(
            approvers.len(),
            things,
            needed,
            &mut |member, thing| match keys.get(thing) {
                Some((_, of_key)) => of_key.iter().any(|claim| is_of(approvers[member], claim)),
                None => signed_in_as(approvers[member]),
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
        // (the proposal is read after the definer was asked)
        let set = read::set_of(record);
        let Some(proposal) = read::proposal(args.id) else {
            return false;
        };
        if proposal.account != account || now() >= proposal.expires {
            return false;
        }
        set.approvals_of(&proposal) >= set.needed_for(&proposal)
    }

    // ---- a member's send is alone ----------------------------------------

    /// The proposal `action` sends, if it is exactly
    /// `sender -> auth-multi::sendPreApproved(id)`.
    fn send_of(action: &Action, sender: AccountNumber) -> Option<u64> {
        if action.sender != sender
            || action.service != SERVICE
            || action.method != MethodNumber::from("sendPreApproved")
        {
            return None;
        }
        psio::from_pssz::<crate::action_structs::sendPreApproved>(&action.rawData)
            .ok()
            .map(|args| args.id)
    }

    /// WHAT IS AROUND THE SEND `sender -> sendPreApproved(id)` that is
    /// being asked for now, in the words it is refused with to a member;
    /// None: it is ALONE. Read from what cannot be made up by whoever
    /// calls: the transaction that runs, and the proposals this service
    /// is running.
    ///
    /// - No proposal is being run: alone when the transaction's actions
    ///   are exactly one, this send by this sender. (The same send made
    ///   from inside another action, by a service's code or through
    ///   `transact::runAs`, is not: the transaction's one action is then
    ///   something else. And a send of ANOTHER proposal made from inside
    ///   the auth check of a transaction that is one send is not: the
    ///   id is read.)
    /// - A proposal is being run: alone when the innermost is the
    ///   sender's own, holds this send and nothing else, and was itself
    ///   sent alone (`Running::only`).
    ///
    /// (What this does not see: code of the member's own that runs in
    /// the transaction BEFORE its one action, which is the auth check of
    /// a member whose auth service is code of its own. Nothing of a
    /// member's runs after its send.)
    fn around(sender: AccountNumber, id: u64) -> Option<&'static str> {
        if let Some(run) = running().last() {
            let alone = run.account == sender.value && run.only == Some(id);
            return (!alone).then_some(NOT_ALONE_IN_PROPOSAL);
        }
        let transact = transact::Wrapper::call();
        let alone = transact.isTransaction()
            && matches!(
                &transact.getTransaction().actions[..],
                [action] if send_of(action, sender) == Some(id)
            );
        (!alone).then_some(NOT_ALONE)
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
            record.definer.is_some(),
            set.control as usize,
            // (inside an action: no gateway asks here, and no sign-in is
            // named)
            0,
            None,
            &ServiceMethod {
                service: SERVICE,
                method: MethodNumber::from(method),
            },
            &transaction_claims(),
        )
    }

    /// Whether one key is two of `members`: two members that are keys
    /// have the same key (`compressed_key`: in whichever of its forms each
    /// has it), whatever code each names. A claim is a hash and a key's
    /// bytes, so such a key would be two claims, and its one holder two
    /// approvals.
    fn one_key_twice(members: &[Member]) -> bool {
        let keys: Vec<Vec<u8>> = members
            .iter()
            .filter_map(|member| member.key.as_ref())
            .map(|key| compressed_key(&key.rawData))
            .collect();
        (1..keys.len()).any(|at| keys[..at].contains(&keys[at]))
    }

    /// A DEFINER'S ANSWER AS THE MEMBERS OF A RECORD: EACH KEY ONCE. Where
    /// several members that are keys have one key (`compressed_key`), one
    /// of them stays and the others leave: the first that the key counts
    /// by while the definer is named (it may approve, and its hash is that
    /// of the code a verifier allowed for the key's type holds now:
    /// `claims_meet`), or the first of them where it counts by none (and
    /// the rule of `setRecord` then refuses it as it refuses any such key).
    fn each_key_once(members: Vec<Member>) -> Vec<Member> {
        let keys: Vec<Option<Vec<u8>>> = members
            .iter()
            .map(|member| member.key.as_ref().map(|key| compressed_key(&key.rawData)))
            .collect();
        let counts = |member: &Member| {
            member.level == APPROVE
                && member
                    .key
                    .as_ref()
                    .is_some_and(|key| is_current_checker(&key.verifier, &key.rawData))
        };
        let mut stays = vec![true; members.len()];
        for at in 0..members.len() {
            if keys[at].is_none() || keys[..at].contains(&keys[at]) {
                continue;
            }
            // (the first member of this key: which of them stays)
            let same: Vec<usize> = (at..members.len())
                .filter(|other| keys[*other] == keys[at])
                .collect();
            if same.len() > 1 {
                let one = same
                    .iter()
                    .copied()
                    .find(|other| counts(&members[*other]))
                    .unwrap_or(at);
                for other in same {
                    stays[other] = other == one;
                }
            }
        }
        members
            .into_iter()
            .zip(stays)
            .filter(|(_, stays)| *stays)
            .map(|(member, _)| member)
            .collect()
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
        // (the same claim twice was refused above, as a member named
        // twice; this is one key under two hashes, or in its two forms)
        check(!one_key_twice(members), KEY_TWICE);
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

    /// SETTLES THE KEYS THAT COME INTO A RECORD (`members`) against the
    /// members it has stored (`stored`), by the rule of
    /// doc/consensus/claims-build.md, 3.3.
    ///
    /// A key that is stored already, with the same 32 bytes and the same
    /// key, is kept as it is: it names the code it was settled with, which
    /// this service holds, whatever its verifier's account holds by now.
    ///
    /// Any other key is new. It must name the code that a verifier allowed
    /// for its type holds now (so a key of a type the table of verifiers
    /// does not know is refused, and so are 32 bytes that begin with the
    /// number of a verifier's account, which name no code). This service
    /// then holds that code (`setcode::holdCode`): it stays stored when the
    /// verifier's account is given other code, and the key goes on being
    /// checked by it.
    fn settle_keys(stored: &[Member], members: &[Member]) {
        for key in members.iter().filter_map(|member| member.key.as_ref()) {
            if stored.iter().any(|member| member.key.as_ref() == Some(key)) {
                continue;
            }
            let hash = &key.verifier;
            check(is_current_checker(hash, &key.rawData), NEW_KEY);
            // (the code row to hold: that of the verifier which holds it)
            let Some(code) = allowed_verifiers(&key.rawData)
                .iter()
                .filter_map(|verifier| checker_code(*verifier))
                .find(|code| code.codeHash == *hash)
            else {
                abort_message(NEW_KEY)
            };
            hold_checker_code(&code);
        }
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
        // WHO MAY ACT AS THE ACCOUNT NOW, WHOLE (`auth_multi_core`), to the
        // members as they are now and to the account; a member that was
        // removed is told that, and not the record. Said every time
        // the members are told, whether or not anything differs (the
        // approvals needed may have changed alone). A reader replaces
        // what it holds with it and asks nothing.
        {
            use auth_multi_core::ui::{AuthMultiUi, MemberLevel};
            use psibase::UiEvents;
            let before: Vec<AccountNumber> = old.iter().map(|(a, _)| *a).collect();
            let after: Vec<AccountNumber> = new.iter().map(|(a, _)| *a).collect();
            let (readers, gone) =
                auth_multi_core::told_of_a_record_change(account, &before, &after);
            if !gone.is_empty() {
                AuthMultiUi::Removed { account }.emit(&gone);
            }
            let mut listed = set.accounts();
            listed.truncate(auth_multi_core::MAX_MEMBERS);
            AuthMultiUi::RecordChanged {
                account,
                members: psio::pssz::BoundedList(
                    listed
                        .into_iter()
                        .map(|(account, level)| MemberLevel { account, level })
                        .collect(),
                ),
                keys: set
                    .members
                    .iter()
                    .filter(|m| m.key.is_some())
                    .count()
                    .min(255) as u8,
                needed: set.needed,
                control: set.control,
                public: read::record(account).is_some_and(|record| record.public),
            }
            .emit(&readers);
        }
        // Whoever is invited is told the members again: what
        // they would join is as it is now. Each alone.
        for invite in read::invites_of(account) {
            invited_event(&invite, set).emit(&[invite.person]);
        }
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

    /// An invite as its event says it, with the members as they are.
    fn invited_event(invite: &Invitation, set: &MemberSet) -> auth_multi_core::ui::AuthMultiUi {
        use auth_multi_core::ui::{AuthMultiUi, MemberLevel};
        let mut listed = set.accounts();
        listed.truncate(auth_multi_core::MAX_INVITE_MEMBERS);
        let wanted =
            read::record(invite.account).map_or(set.needed, |record| read::wanted(&record).0);
        AuthMultiUi::Invited {
            account: invite.account,
            person: invite.person,
            by: invite.by,
            level: invite.level,
            needed: set.needed,
            wanted,
            members: psio::pssz::BoundedList(
                listed
                    .into_iter()
                    .map(|(account, level)| MemberLevel { account, level })
                    .collect(),
            ),
        }
    }

    /// Who is told of an invite of `account` to `person`, and of its end.
    fn invite_readers(
        account: AccountNumber,
        person: AccountNumber,
        set: &MemberSet,
    ) -> Vec<AccountNumber> {
        let members: Vec<AccountNumber> = set.accounts().iter().map(|(a, _)| *a).collect();
        auth_multi_core::told_of_an_invite(account, person, &members)
    }

    /// Stores the invite (replacing one to the same person) and says it.
    /// The checks every invite passes, however it is made.
    fn make_invite(
        record: &Record,
        set: &MemberSet,
        person: AccountNumber,
        level: u8,
        label: String,
        by: AccountNumber,
    ) {
        use psibase::UiEvents;
        let account = record.account;
        check(
            (VIEW..=APPROVE).contains(&level),
            "a level is 1 (view), 2 (propose) or 3 (approve)",
        );
        check(label.len() <= MAX_LABEL_BYTES, "a label is too long");
        check(
            person != account,
            "an account is not a member of its own record",
        );
        if !accounts::Wrapper::call().exists(person) {
            abort_message(&format!("member {} does not exist", person));
        }
        check(set.level_of(person) == NONE, "already a member");
        let open = read::invites_of(account);
        let again = open.iter().any(|invite| invite.person == person);
        check(
            again || record.members.len() + open.len() < MAX_MEMBERS,
            "too many members and invites",
        );
        let invite = Invitation {
            account,
            person,
            level,
            by,
            when: now(),
            label,
        };
        InviteTable::read_write().put(&invite).unwrap();
        invited_event(&invite, set).emit(&invite_readers(account, person, set));
    }

    /// Erases the invite and says how it ended.
    fn close_invite(invite: &Invitation, set: &MemberSet, how: u8) {
        use psibase::UiEvents;
        InviteTable::read_write().erase(&(invite.account, invite.person));
        auth_multi_core::ui::AuthMultiUi::InviteClosed {
            account: invite.account,
            person: invite.person,
            how,
        }
        .emit(&invite_readers(invite.account, invite.person, set));
    }

    /// MAKES A SHARED ACCOUNT. Creates the account `name` with this
    /// service as its auth service, writes its record with THE SENDER AS
    /// ITS ONLY MEMBER (an approver), and invites each of
    /// `invited`, who are no members until they accept (`acceptInvite`).
    ///
    /// `needed` and `control` are the approvals the account is asked to
    /// need for a send and for a change of control once enough have
    /// accepted: from 1 to the sender plus the invited approvers. What it
    /// needs from now is never more than the approvers that have accepted
    /// (`auth_multi_core::numbers_in_force`): 1 while the sender is
    /// alone, raised each time somebody accepts.
    ///
    /// Sent by anybody, as itself. Aborts if the name is taken or is not
    /// one the sender may make.
    ///
    /// (A numbered name of this service's own, `auth-multi+1` to
    /// `auth-multi+255`, is refused here in the words `accounts` has for a
    /// numbered name: `accounts` lets a base make its numbered names, and
    /// the base it would see is this service, whoever asked.)
    #[action]
    fn newAccount(name: AccountNumber, needed: u8, control: u8, invited: Vec<Invited>) {
        // A numbered name is its base's to make: `accounts` asks that the
        // sender be the base, and the sender it sees here is this service.
        // So a numbered name of this service's own would be made for
        // whoever asks. It is nobody's to make here.
        if name.is_subaccount() && name.base() == SERVICE {
            abort_message("Subaccounts can only be created by the primary account");
        }
        let sender = get_sender();
        check(invited.len() <= MAX_INVITES, "too many people");
        let approvers = invited.iter().filter(|i| i.level == APPROVE).count();
        check(
            auth_multi_core::may_be_wanted(needed, control, approvers),
            "the approvals needed are from 1 to the number who may approve, and no more for a send than for a change of control",
        );
        check(
            name != sender,
            "an account is not a member of its own record",
        );
        for (i, one) in invited.iter().enumerate() {
            check(one.person != sender, "you are a member already");
            check(
                !invited[..i].iter().any(|other| other.person == one.person),
                "a member is named twice",
            );
        }
        accounts::Wrapper::call().newAccount(name, SERVICE, accounts::NewAccountMode::RequireNew);
        let (in_force, in_force_control) = auth_multi_core::numbers_in_force(needed, control, 1);
        let record = Record {
            account: name,
            members: vec![Member {
                account: Some(sender),
                key: None,
                level: APPROVE,
                label: String::new(),
            }],
            needed: in_force,
            control: in_force_control,
            public: false,
            lifetime: DEFAULT_LIFETIME,
            definer: None,
            changes: 1,
            changed: now(),
        };
        RecordTable::read_write().put(&record).unwrap();
        WantedTable::read_write()
            .put(&Wanted {
                account: name,
                needed,
                control,
                changes: record.changes,
            })
            .unwrap();
        let set = read::set_of(&record);
        publish(name, &set);
        for one in invited {
            make_invite(&record, &set, one.person, one.level, String::new(), sender);
        }
    }

    /// The account invites each of `invites` (a person, a level, a label)
    /// to be a member: none of them is a member until it accepts
    /// (`acceptInvite`). Sent by the account, as a change of control (by a
    /// proposal that met the control rule, or with claims that meet it).
    /// An invite to the same person that is open is replaced. All of them
    /// or none: one that cannot be made aborts the action. Refused while
    /// the account names a definer.
    #[action]
    fn inviteMembers(account: AccountNumber, invites: Vec<Invite>) {
        check(
            get_sender() == account,
            "an account's record is changed by the account itself",
        );
        let record = controlling(account);
        check(record.definer.is_none(), DEFINED);
        check(has_control(&record, "inviteMembers"), NEEDS_CONTROL);
        // (the members' auth services were asked: the record as it is now)
        let record = controlling(account);
        check(record.definer.is_none(), DEFINED);
        check(!invites.is_empty(), "nobody is invited");
        check(invites.len() <= MAX_INVITES, "too many people");
        let by = match unsafe { (CONTROL_PASS, CONTROL_BY) } {
            (pass, by) if pass == account.value && by != 0 => AccountNumber::new(by),
            _ => account,
        };
        let set = read::set_of(&record);
        for (i, one) in invites.iter().enumerate() {
            check(
                !invites[..i].iter().any(|other| other.person == one.person),
                "a member is named twice",
            );
            make_invite(&record, &set, one.person, one.level, one.label.clone(), by);
        }
    }

    /// The sender accepts the invite of `account`: from now it is a member
    /// at the level it was invited at, the registry is told, and the
    /// approvals the account needs are raised toward what it was asked to
    /// need, as far as the approvers that have accepted allow.
    #[action]
    fn acceptInvite(account: AccountNumber) {
        let sender = get_sender();
        let Some(invite) = read::invite(account, sender) else {
            abort_message("no such invite")
        };
        let mut record = controlling(account);
        check(record.definer.is_none(), DEFINED);
        let before = read::set_of(&record);
        check(before.level_of(sender) == NONE, "already a member");
        check(record.members.len() < MAX_MEMBERS, "too many members");
        let (wanted_needed, wanted_control) = read::wanted(&record);
        close_invite(&invite, &before, auth_multi_core::INVITE_ACCEPTED);
        record.members.push(Member {
            account: Some(sender),
            key: None,
            level: invite.level,
            label: invite.label.clone(),
        });
        let approvers = record.members.iter().filter(|m| m.level == APPROVE).count();
        let (needed, control) =
            auth_multi_core::numbers_in_force(wanted_needed, wanted_control, approvers);
        record.needed = needed;
        record.control = control;
        record.changes += 1;
        record.changed = now();
        RecordTable::read_write().put(&record).unwrap();
        let wanted = WantedTable::read_write();
        if (needed, control) == (wanted_needed, wanted_control) {
            wanted.erase(&account);
        } else {
            wanted
                .put(&Wanted {
                    account,
                    needed: wanted_needed,
                    control: wanted_control,
                    changes: record.changes,
                })
                .unwrap();
        }
        let set = read::set_of(&record);
        publish(account, &set);
        accounts::Wrapper::call().incAuthSeq(account);
    }

    /// The sender declines the invite of `account`.
    #[action]
    fn declineInvite(account: AccountNumber) {
        let Some(invite) = read::invite(account, get_sender()) else {
            abort_message("no such invite")
        };
        close_invite(
            &invite,
            &invite_set(account),
            auth_multi_core::INVITE_DECLINED,
        );
    }

    /// The invite of `account` to `person` is taken back: by whoever made
    /// it, or by the account.
    #[action]
    fn withdrawInvite(account: AccountNumber, person: AccountNumber) {
        let sender = get_sender();
        let Some(invite) = read::invite(account, person) else {
            abort_message("no such invite")
        };
        check(
            sender == invite.by || sender == account,
            "not authorized: only who made the invite, or the account",
        );
        close_invite(
            &invite,
            &invite_set(account),
            auth_multi_core::INVITE_WITHDRAWN,
        );
    }

    /// The members an invite's end is told to: none if the account is no
    /// longer under this service.
    fn invite_set(account: AccountNumber) -> MemberSet {
        read::controlling(account)
            .filter(|record| record.definer.is_none())
            .map_or(
                MemberSet {
                    members: Vec::new(),
                    needed: 1,
                    control: 1,
                },
                |record| read::set_of(&record),
            )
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
    /// (`accounts::setAuthServ`), then `refresh`.
    ///
    /// IT ADDS NO ACCOUNT. Every account `members` names must be a member
    /// of the stored record already: it may leave members out, change
    /// their levels and labels, and add or remove keys. One that is no
    /// member aborts the action with "<name> is not a member: invite
    /// them" (`inviteMembers`; it is a member once it accepts). So the
    /// approvals it sets are never more than the approvers that are
    /// members can give (`validate`).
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
        if let Some(existing) = read::record(account) {
            check(existing.definer.is_none(), DEFINED);
            if read::in_force(account) {
                check(has_control(&existing, "setRecord"), NEEDS_CONTROL);
            }
        }
        // (the members' auth services were asked: the record as it is now)
        let existing = read::record(account);
        if let Some(existing) = &existing {
            check(existing.definer.is_none(), DEFINED);
        }
        validate(account, &members, needed, control);
        let accounts_of =
            |members: &[Member]| members.iter().filter_map(|m| m.account).collect::<Vec<_>>();
        let members_now = existing
            .as_ref()
            .map_or(Vec::new(), |record| accounts_of(&record.members));
        if let Some(name) =
            auth_multi_core::named_but_no_member(&members_now, &accounts_of(&members))
        {
            abort_message(&auth_multi_core::not_a_member_text(name));
        }
        check(
            (MIN_LIFETIME..=MAX_LIFETIME).contains(&lifetime),
            "the lifetime is out of bounds",
        );
        // A KEY THAT IS NOT IN THE STORED RECORD NAMES THE CODE A VERIFIER
        // OF ITS TYPE HOLDS NOW, and that code is held from here.
        settle_keys(
            existing
                .as_ref()
                .map_or(&[][..], |record| &record.members[..]),
            &members,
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
    /// that moment becomes the stored list, each key of it once
    /// (`each_key_once`).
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
                if read::in_force(account) {
                    check(has_control(&record, "setDefiner"), NEEDS_CONTROL);
                    // (the members' auth services were asked: the record as
                    // it is now)
                    record = match read::record(account) {
                        Some(record) if record.definer.is_none() => record,
                        _ => abort_message(DEFINED),
                    };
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
                let mut set = read::set_of(&record);
                // (a definer was asked: the record as it is now. If its
                // code named another definer meanwhile, nothing is given
                // back here.)
                let asked = record.definer;
                record = match read::record(account) {
                    Some(record) if record.definer == asked => record,
                    _ => abort_message(DEFINED),
                };
                // A RECORD NEVER HOLDS ONE KEY TWICE, and a definer's
                // answer may: each key stays once, as it counted.
                set.members = each_key_once(set.members);
                validate(account, &set.members, set.needed, set.control);
                // The answer becomes the stored list by the rule of
                // `setRecord`. No members are stored while a definer is
                // named, so every key of its answer is a new key.
                settle_keys(&record.members, &set.members);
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
    /// proposal of `sender` (it needs no signature), or when enough
    /// Approve members are met, each by a thing of its own: a key among
    /// `claims` or, at a node's gateway, the request's one sign-in
    /// (`claims_meet`). The control rule's number for an action that
    /// changes control.
    ///
    /// `signedIn`: the account whose sign-in the request carries, where a
    /// node's gateway asks; otherwise none. It is one thing a member that
    /// is an account can be met by: that member's own auth service is
    /// asked about it with no claim. With a key's claim no sign-in is
    /// named. `flags` are passed on whole each time.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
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
        let needed = if is_control(action.service, action.method) {
            set.control
        } else {
            set.needed
        };
        claims_meet(
            sender,
            &set,
            record.definer.is_some(),
            needed as usize,
            flags,
            signedIn,
            &action,
            &claims,
        )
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

    /// The number asked: `control` for a method that changes control (or
    /// a pattern that can), `needed` for any other method. WITH NO METHOD
    /// NAMED THE QUESTION IS ABOUT EVERY ACTION (`psibase::auth::is_auth`),
    /// the control actions among them: the larger of the two.
    fn needed_for_method(set: &MemberSet, method: &Option<ServiceMethod>) -> usize {
        match method {
            Some(method) if is_control_pattern(method.service, method.method) => {
                set.control as usize
            }
            Some(_) => set.needed as usize,
            None => set.needed.max(set.control) as usize,
        }
    }

    /// Every approving seat of a set: its Approve members that are accounts
    /// and its keys (always approvers), each once (a key by
    /// `compressed_key`). For a STORED record these are the seats
    /// `validate` counts toward `needed`. A DEFINER'S ANSWER is taken as it
    /// is (`read::set_of`): an account or a key named twice is one seat
    /// here, while `claims_meet` takes every Approve entry and pairs a key
    /// named twice once. (The main line's mend of gofractally/psibase#3339
    /// pairs no keys: two seats there. At the join this count stands.)
    fn approving_seats(set: &MemberSet) -> usize {
        let mut keys: Vec<Vec<u8>> = Vec::new();
        for member in &set.members {
            if let (None, Some(key), APPROVE) = (member.account, &member.key, member.level) {
                let key = compressed_key(&key.rawData);
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        set.approvers().len() + keys.len()
    }

    /// Whether the accounts a walk found may act for `sender`:
    /// `authorizers` are those a caller found by a walk of who stands
    /// behind whom. THE CALLERS: transact's `check_auth` (both builds), for
    /// the requester of a `runAs` and for `transact::isAuth`, whose answers
    /// change with this rule too; the staged-transaction service's policy
    /// (`does_auth`, `does_reject`) at its four call places; auth-delg,
    /// with this account alone, for an account it owns that stands behind
    /// the question itself; and the library's `psibase::is_auth` (two query
    /// services, each about the one account signed in: unchanged).
    ///
    /// FROM A WALK AT MOST ONE SEAT IS COUNTED: a walk cannot tell two acts
    /// of two people from one act of one person who stands behind two
    /// members (an account one member owns is found behind that member's
    /// one signature). The answer is yes only where
    /// - the account itself is among them, for what `needed` may do: a
    ///   method that is named and changes no control
    ///   (gofractally/psibase#2666); or
    /// - the number asked (`needed`, or `control` for a change of control)
    ///   is at most 1, and at least one Approve member is among them.
    ///
    /// WITH NO METHOD NAMED the question is about every action, the control
    /// actions among them: the number asked is the larger of the two, and
    /// the account's own word is not taken as an acceptance, as it is not
    /// for a control action (as a REJECTION it always is: `isRejectSys`).
    /// Only `transact::isAuth` asks so, and only tests call that; where its
    /// target is among the accounts given, it answers yes by itself and
    /// asks nothing here, so through it the half about the account's own
    /// word is never seen, only the number. ONE INPUT WHERE THE LETTER IS
    /// NOT MET, by reading: a definer's answer may name the account itself
    /// as an Approve member (a stored record cannot); asked about the
    /// account behind itself, with no method named or a control method, the
    /// answer is then yes by the count of members where the number asked is
    /// 1. Nothing is gained: one approval is asked.
    ///
    /// So BY THIS SERVICE'S ANSWERS an account that needs two or more is
    /// acted for only (i) by its own transaction with enough keys
    /// (`checkAuthSys`: one key, one member) or (ii) by its own proposal,
    /// by seat. (Transact asks no auth service where the account itself, or
    /// a sub-account's base account, asks it to run an action, and a
    /// service with the privilege calls as any sender: the chain's rules.)
    #[action]
    fn isAuthSys(
        sender: AccountNumber,
        authorizers: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        read::record(sender).is_some_and(|record| {
            // The account itself stands behind the question (it accepted a
            // staged transaction, by a route that does not say with how
            // many approvals): that is enough for what `needed` may do, and
            // for nothing else (gofractally/psibase#2666): not for a
            // control action, and not where no method is named, which asks
            // about every action. For anything else its members are looked
            // at as if it had not.
            if authorizers.contains(&sender)
                && matches!(&method, Some(m) if !is_control_pattern(m.service, m.method))
            {
                return true;
            }
            let set = read::set_of(&record);
            needed_for_method(&set, &method) <= 1 && set.count_among(&authorizers) >= 1
        })
    }

    /// Whether the rejecters a walk found close the question for `sender`.
    ///
    /// THE ACCOUNT'S OWN WORD REJECTS: yes where the account itself is
    /// among `rejecters`, whatever the method (a refusal needs no control
    /// rule). It rejects by its own transaction with enough keys, by its
    /// own proposal and, where it needs one, by one member's
    /// `transact::runAs`: such a member so closes any staged transaction of
    /// the account, a change of control too. Nothing that could run is
    /// lost: with control two or more no acceptance runs a staged change of
    /// control; with control one, one member acts for it in everything.
    ///
    /// Otherwise A WALK GIVES ONE SEAT (the rule of `isAuthSys`), however
    /// many members it found behind whoever rejected: yes only where
    /// - an Approve member that is an account is among `rejecters` (nobody
    ///   rejecting closes nothing); and
    /// - with that one seat taken away, fewer approving seats are left than
    ///   the number asked (`needed_for_method`). The seats are EVERY
    ///   approving seat of the record, its keys included
    ///   (`approving_seats`): a key rejects nothing through a walk, and is
    ///   a seat that may still approve.
    ///
    /// (Weighed against the accounts alone, one account and one key that
    /// need two "rejected" all that was staged, with nobody rejecting:
    /// gofractally/psibase#3339.)
    #[action]
    fn isRejectSys(
        sender: AccountNumber,
        rejecters: Vec<AccountNumber>,
        method: Option<ServiceMethod>,
    ) -> bool {
        read::record(sender).is_some_and(|record| {
            if rejecters.contains(&sender) {
                return true;
            }
            let set = read::set_of(&record);
            set.count_among(&rejecters) >= 1
                && 1 + needed_for_method(&set, &method) > approving_seats(&set)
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
        // An Approve member's proposal carries the approval of ITS SEAT
        let approvals = if level == APPROVE {
            vec![Approval {
                member: sender,
                when: now,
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
        // THE PROPOSAL, WHOLE as its members are shown it
        // (`auth_multi_core`), to the same readers: a reader holds it
        // from this and asks nothing.
        {
            use auth_multi_core::ui::{AuthMultiUi, Method};
            use psibase::UiEvents;
            let mut readers: Vec<AccountNumber> = set.accounts().iter().map(|(a, _)| *a).collect();
            for other in [proposal.proposer, proposal.account] {
                if !readers.contains(&other) {
                    readers.push(other);
                }
            }
            AuthMultiUi::ProposalMade {
                id,
                account,
                proposer: sender,
                reason: psio::pssz::BoundedString(proposal.reason.clone()),
                expires: proposal.expires,
                control: proposal.control,
                approved: !proposal.approvals.is_empty(),
                methods: psio::pssz::BoundedList(
                    proposal
                        .actions
                        .iter()
                        .map(|action| Method {
                            service: action.service,
                            method: action.method,
                        })
                        .collect(),
                ),
            }
            .emit(&readers);
        }
        id
    }

    /// The sender, an Approve member of the proposal's account, approves
    /// it, as itself: THE APPROVAL OF ITS SEAT, and of no other. The
    /// sender is whoever the chain says sent this action, by whatever
    /// route its own auth service allows; no claim is read here and no
    /// key is kept, so a key that stands behind two members approves once
    /// as each. Returns whether the approvals it needs are now there:
    /// then it can be sent, `sendPreApproved` (by the account, which
    /// anybody may push; or by a member who may send). A proposal that
    /// was closed while this action asked a definer who the members are
    /// stays closed: nothing is approved, and the answer is no.
    #[action]
    fn approve(id: u64) -> bool {
        let sender = get_sender();
        let asked = proposal(id);
        check(now() < asked.expires, EXPIRED_TEXT);
        let set = read::set_of(&controlling(asked.account));
        check(set.level_of(sender) == APPROVE, NOT_APPROVER);
        // THE PROPOSAL AS IT IS NOW: a definer was asked who the members
        // are, and its code may have acted on this proposal meanwhile.
        // Closed meanwhile, it stays closed: nothing is approved.
        let Some(mut proposal) = read::proposal(id) else {
            return false;
        };
        check(
            !proposal.approvals.iter().any(|a| a.member == sender),
            "already approved",
        );
        proposal.approvals.push(Approval {
            member: sender,
            when: now(),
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

    /// The send of an approved proposal. THE AUTHORITY IS THE PROPOSAL'S
    /// APPROVALS; whoever sends it brings none and gets none, and is the
    /// one billed. Two may send it:
    ///
    /// - THE PROPOSAL'S ACCOUNT, as the one action of a transaction that
    ///   needs no signature (`checkAuthSys` accepts exactly that), so the
    ///   account is billed. This is the send that is tried first.
    /// - A MEMBER WHO MAY PROPOSE OR APPROVE, as an action of the
    ///   member's own transaction, which the member signs and is billed
    ///   for like any other: for an account that cannot pay. The same
    ///   test of the sender in the members of the proposal's account as
    ///   they are now that `propose` makes, whether or not it approved
    ///   (an account that is a member sends by a proposal of its own).
    ///   A MEMBER'S SEND IS ALONE (`around`): the one action of its
    ///   transaction, or, for a member that is an account under this
    ///   service, the one action of a proposal of its own that was sent
    ///   alone. Anything else of anybody's in the transaction, before or
    ///   after, and the send made from inside another action, are
    ///   refused: the member pays, and gets nothing by sending.
    ///
    /// Anybody else is refused, before anything is said of the proposal
    /// but that it exists: a View member and somebody who is no member do
    /// not pick the moment the account acts.
    ///
    /// Aborts unless the proposal has the approvals it needs now;
    /// otherwise erases it and runs its actions as the account, in
    /// order. If one of them aborts, so does this (and the transaction it
    /// is in), and the proposal and its approvals stay.
    #[action]
    fn sendPreApproved(id: u64) {
        let sender = get_sender();
        let set = read::set_of(&controlling(proposal(id).account));
        // THE PROPOSAL AS IT IS NOW: a definer was asked who the members
        // are, and its code may have acted on this proposal meanwhile.
        // Closed meanwhile, nothing is sent: `no such proposal`.
        let proposal = proposal(id);
        let by_the_account = sender == proposal.account;
        // The proposal this one sends as a member of another account, if
        // its actions are exactly that one send.
        let lone = match &proposal.actions[..] {
            [action] => send_of(action, proposal.account),
            _ => None,
        };
        // What is around this send. (Asked where it is used: of a
        // member's send, and of the send of a proposal that is one send.
        // The account's own send of anything else reads nothing more
        // than it did.)
        let around = if by_the_account && lone.is_none() {
            None
        } else {
            around(sender, id)
        };
        if !by_the_account {
            let level = set.level_of(sender);
            check(level != VIEW, ONLY_VIEW);
            check(level >= PROPOSE, NOT_SENDER);
            // A MEMBER'S SEND IS ALONE.
            if let Some(not_alone) = around {
                abort_message(not_alone);
            }
        }
        check(now() < proposal.expires, EXPIRED_TEXT);
        let (have, needed) = (set.approvals_of(&proposal), set.needed_for(&proposal));
        if have < needed {
            abort_message(&format!(
                "proposal is not approved: {} of {} approvals",
                have, needed
            ));
        }
        // WHO SENT IT, as the history and the event say it: the account's
        // own send names nobody, as it always has (what a chain holds from
        // before reads the same); a member who sent it, and paid for it, is
        // named.
        let named = if by_the_account {
            AccountNumber::new(0)
        } else {
            sender
        };
        close(&proposal, EXECUTED, named, String::new());
        tell(
            Event::Sent {
                id,
                account: proposal.account.value,
                actor: named.value,
            },
            &set,
            &proposal,
        );
        // This service is the account's auth service: transact asks
        // nothing more for an action the account sends.
        let (pass, by) = unsafe { (CONTROL_PASS, CONTROL_BY) };
        if proposal.control {
            unsafe {
                CONTROL_PASS = proposal.account.value;
                CONTROL_BY = proposal.proposer.value;
            }
        }
        // From here the account acts. Sent by a member, the keys of the
        // transaction are that member's and are read for nothing
        // (`SENDING`); sent by the account, they are its own.
        let members = u32::from(!by_the_account);
        unsafe { SENDING += members };
        // (What a send made from inside these actions finds: whose
        // proposal runs, and the one send it may make as a member, if it
        // is one send and nothing was around this one.)
        running().push(Running {
            account: proposal.account.value,
            only: lone.filter(|_| around.is_none()),
        });
        for action in proposal.actions {
            transact::Wrapper::call().runAs(action, Vec::new());
        }
        running().pop();
        unsafe {
            SENDING -= members;
            CONTROL_PASS = pass;
            CONTROL_BY = by;
        }
    }

    /// The sender, an Approve member, rejects the proposal with a reason
    /// (taking back its approval if it gave one). Once so many have
    /// rejected that the approvals needed can no longer be reached, the
    /// proposal is closed as rejected.
    #[action]
    fn reject(id: u64, reason: String) {
        let sender = get_sender();
        let asked = proposal(id);
        check(now() < asked.expires, EXPIRED_TEXT);
        check(reason.len() <= MAX_REASON_BYTES, "the reason is too long");
        let set = read::set_of(&controlling(asked.account));
        check(set.level_of(sender) == APPROVE, NOT_APPROVER);
        // THE PROPOSAL AS IT IS NOW (`approve`): closed meanwhile, it stays
        // as it was closed, and there is nothing left to reject.
        let Some(mut proposal) = read::proposal(id) else {
            return;
        };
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
