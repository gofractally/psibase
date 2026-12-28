//! The interface of `auth-multi`'s client plugin (gofractally/psibase#2536).
//!
//! For the service's own pages (People, Waiting, the approval page) and
//! for the host when a send unwinds through a shared account:
//!
//! - READS, each the query of the same name of `auth-multi+1`, answered
//!   to whoever is signed in under that service's own rules;
//! - THE NAMES OF ACCOUNTS (`names`): those reads, and the service, say an
//!   account as the text of its number, which is no name where the name
//!   does not fit the number (`#...`); a page asks here for the names of
//!   the accounts it holds, all of one drawing together;
//! - COMMANDS, each one action of `auth-multi` sent by the signed-in
//!   person: `approve`, `reject`, `withdraw`, `propose_set_record`,
//!   `propose_invite_members`, `create`, `accept_invite`,
//!   `decline_invite`;
//!   (the account's own unsigned send of an approved proposal is the
//!   legacy plugin's, `auth-multi:plugin/api.send-pre-approved`: the host
//!   call for it is invited to that kind of plugin);
//! - THE AUTH PLUGIN CONTRACT (notes/roles/auth-plugin-contract.md):
//!   `wrap`, `render`, `working_on`, `page`, `level`.
//!
//! Account names are text, levels and outcomes the service's words, times
//! as the service writes them (ISO 8601, UTC). Packed bytes are bytes
//! (hex text to a page, as every client plugin's bytes are).

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "auth-multi";

/// One member: an account, or a key (`key` set).
///
/// A KEY'S CHECKER IS 32 BYTES, NEVER A NAME. `checker` is the hash of the
/// code that checks the key's signatures, as the record holds it: what a
/// claim for the key names. A page that hands a record back
/// (`propose_set_record`) hands back, for A KEY THAT STAYS, the 32 bytes it
/// read here: they are taken as they were read and never replaced. A NEW
/// KEY is handed in with `checker` EMPTY: no page works out a hash. The
/// plugin gives the key the hash of the code that the checker account of the
/// key's type holds now, from the node's list, and refuses in words where
/// that list has no checker for the type. A checker of 32 zero bytes is
/// refused both ways: they name no code.
///
/// WHICH OF THE TWO A KEY IS, THE CALLER SAYS, by handing the checker in or
/// not. The plugin does not look at the record: a key the record holds,
/// handed in with `checker` empty, is taken for a new key (the plugin is
/// not always shown the record, so it could not check this for every
/// caller).
///
/// ONE STRUCT, BOTH WAYS, AND ONE MEMBER THAT GOES ONE WAY ONLY.
/// `checker_account` is a name TO SHOW. `record` answers it. A page does
/// not hand it back: it may be left out of a member that is handed in
/// (which is why it is optional: a host reads a member that is left out
/// only where it is optional), and whatever is there is not read, not
/// compared and never made into a hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Member {
    /// Empty for a key.
    pub account: String,
    /// The hash of the code that checks the key's signatures: 32 bytes.
    /// Empty for an account, and for a new key that is handed in.
    pub checker: Vec<u8>,
    /// FOR SHOWING ONLY. In what `record` answers it is always there: the
    /// name of the checker account of this chain that holds the code of
    /// `checker` now; empty where no checker account holds that code any
    /// more, and for an account. In a member that is handed in it is left
    /// out, and is ignored where it is not.
    pub checker_account: Option<String>,
    pub key: Vec<u8>,
    /// `view`, `propose` or `approve`.
    pub level: String,
    pub label: String,
}

/// One person a shared account invites: when it is made (`create`), or
/// later (`propose_invite_members`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Invite {
    pub person: String,
    /// `view`, `propose` or `approve`.
    pub level: String,
}

/// The facts of the rule a new shared account's name follows. The members
/// are named as the pages read them (auth-delg's `NameRule`: the same
/// rule, of the same service, `accounts`).
#[allow(non_snake_case)]
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct NameRule {
    /// The fewest and the most characters.
    pub min: u32,
    pub max: u32,
    /// Every character a name may have, each once.
    pub allowed: String,
    /// It must start with a letter.
    pub firstLetter: bool,
    /// It may end with a hyphen.
    pub lastHyphen: bool,
    /// It must have a digit somewhere.
    pub digit: bool,
    /// What it may not start with.
    pub reserved: Vec<String>,
    /// It may have two hyphens in a row.
    pub doubleHyphen: bool,
}

/// Somebody an account has invited, who has not accepted (`record`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct InvitedPerson {
    pub account: String,
    /// `view`, `propose` or `approve`.
    pub level: String,
    /// Who invited them.
    pub by: String,
}

/// Who controls an account (`record`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Record {
    pub account: String,
    pub status: String,
    pub members: Vec<Member>,
    pub members_hidden: bool,
    /// Who is invited and has not accepted: no members.
    pub invited: Vec<InvitedPerson>,
    /// The service that defines the members; empty: the record does.
    pub defined_by: String,
    pub approvals_needed: u32,
    pub approvers: u32,
    pub public: bool,
    pub control_needed: u32,
    /// Seconds a proposal stays open when it does not say.
    pub lifetime: u32,
    pub changes: u32,
    pub changed: String,
    pub your_level: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Approval {
    pub member: String,
    pub when: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Rejection {
    pub member: String,
    pub when: String,
    pub reason: String,
}

/// One agreement a send needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Step {
    pub account: String,
    pub have: u32,
    pub needed: u32,
    /// The open proposal of that account in which it is deciding; 0: none.
    pub proposal: u64,
}

/// One action: who sends it, the service, the method, the packed arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Act {
    pub sender: String,
    pub service: String,
    pub method: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Proposal {
    pub id: u64,
    pub account: String,
    pub on_behalf_of: Vec<String>,
    /// The proposal (of another account) this one would approve; 0: none.
    pub points_at: u64,
    pub proposer: String,
    pub reason: String,
    pub proposed: String,
    pub expires: String,
    pub expired: bool,
    pub control: bool,
    pub approved: Vec<Approval>,
    pub rejected: Vec<Rejection>,
    pub can_still_approve: Vec<String>,
    pub approvals_needed: u32,
    pub approvals: u32,
    pub complete: bool,
    pub steps: Vec<Step>,
    pub sent_as: String,
    pub actions: Vec<Act>,
    /// What an approver must be told before approving, beyond what each action says of itself: one line for
    /// each action that needs it (today: a record that leaves the account public, [`PUBLIC_MEANS`]).
    pub cautions: Vec<String>,
}

/// WHAT "PUBLIC" OPENS (the owner, 2026-12-14): "Everything a View member sees, in every app: balances, files,
/// messages. A view would not be a view if it had a subset of permission ... Useful for case of audit. Views /
/// read only are always billed to the user doing the viewing not the role." THERE IS NO LESSER PUBLIC: no word
/// and no code here may suggest a part of the account can be opened. Said wherever the account is made public,
/// before it is proposed, and to every approver. (The page's plugin keeps the same words, `logic::PUBLIC_MEANS`.)
/// THE PLAIN LINE OF AN ACTION that no plugin says more of: its service and
/// its method (gofractally/psibase#2718 item 8).
///
/// A METHOD IS A NUMBER, and what the service answers of an action is the
/// text of that number: the name in small letters where the name fits the
/// number, and `#` and the digits of a hash where it does not. That second
/// text is no name and tells a person nothing. No call of the host gives a
/// plugin or a page another service's own spelling of its method (the
/// node's tools read it from the service's installed schema:
/// rust/psibase/src/schema.rs, `method_name`), so the line of such an
/// action says its service alone. The number itself is said where the
/// action is shown whole (Details), and is what is packed and hashed.
pub fn plain_line(service: &str, method: &str) -> String {
    if method.starts_with('#') {
        service.to_string()
    } else {
        format!("{service} · {method}")
    }
}

pub const PUBLIC_MEANS: &str = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Method {
    pub service: String,
    pub method: String,
}

/// How a proposal ended (`history`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Closed {
    pub id: u64,
    pub account: String,
    /// `executed`, `rejected`, `expired` or `withdrawn`.
    pub outcome: String,
    /// Who ended it; empty: nobody (an expiry, and the account's own
    /// send). A send a member made and paid for names that member.
    pub by: String,
    pub when: String,
    pub proposer: String,
    pub reason: String,
    pub close_reason: String,
    pub proposed: String,
    pub control: bool,
    pub approved: Vec<Approval>,
    pub rejected: Vec<Rejection>,
    pub methods: Vec<Method>,
}

/// What a send by a person in a role would be (`send_outcome`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Outcome {
    /// `refused`, `propose`, `propose-and-approve` or `approve-and-send`.
    pub outcome: String,
    pub approvals_needed_after: u32,
    pub can_approve: Vec<String>,
}

/// What `wrap` answers: exactly one of two (`kind`). It names no key to
/// sign with: this plugin's `wrap` answers what the parent sends instead,
/// or why nothing is sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Wrapped {
    /// `parent-actions`: `actions` is what the parent sends instead.
    /// `refused`: `reason` says why.
    pub kind: String,
    pub actions: Vec<Act>,
    /// `refused`: why nothing is sent. `parent-actions`: empty, or WHAT
    /// COULD NOT BE READ while the send was wrapped (the account's record,
    /// or a member of it), in the words that read failed with: the send
    /// goes by proposal all the same, and a failed read is not passed over
    /// in silence.
    pub reason: String,
}

/// What `render` answers for one of this service's own actions.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Rendered {
    /// At most 60 characters. An account is said by its name; one the host
    /// has no name for, as the text of its number.
    pub headline: String,
    /// A path on this service's own site that shows it in full. EMPTY:
    /// NONE (an account's page is addressed by the account's name: there is
    /// no address for an account the host has no name for).
    pub detail: String,
}

/// What `working_on` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Working {
    /// `none`, `deciding`, `sent` or `declined`.
    pub state: String,
    pub headline: String,
    /// A path on this service's own site; empty: none (as [`Rendered::detail`]).
    pub link: String,
}

/// A send that waits for the person's word on the approval page
/// (`pending_wrap`): what the account is to send, and as whom the person
/// would propose it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct WrapAsk {
    pub id: String,
    pub account: String,
    /// Who proposes: the next account toward the person, or the person.
    pub proposer: String,
    pub actions: Vec<Act>,
    /// What each action says, where its owner could be asked.
    pub headlines: Vec<String>,
    pub approvals_needed: u32,
    pub approvers: u32,
    /// `propose` or `approve`: the proposer's level.
    pub level: String,
    /// The record's setting, seconds.
    pub lifetime: u32,
    /// Empty: the three numbers above are the record's, or the record is
    /// not shown to this person (then they are 0). Otherwise the record
    /// WAS NOT READ, and this says why, each case in a sentence of its
    /// own: the read failed (the words it failed with), the record was
    /// answered and cannot be read (what of it), the service has no
    /// record of the account. The numbers are then no rule and are not
    /// shown as one.
    pub unread: String,
}

/// A shared account of the signed-in person: the registry's row of an
/// account that is under this service.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Shared {
    pub account: String,
    /// `view`, `propose` or `approve`.
    pub level: String,
    /// The role it is reached through; empty: the person's own.
    pub via: String,
    pub waiting: u32,
    pub ready: u32,
}

interface! {
    pub trait Api = "auth-multi" {
        fn login(user: String, service: String, chain: String);

        // ---- reads (the queries of auth-multi+1) ----
        fn may_act(role: String, person: String) -> String;
        /// None: the account is not under this service, or is not shown to the asker.
        fn record(account: String) -> Option<Record>;
        fn awaiting(person: String) -> Vec<Proposal>;
        fn proposals_of(account: String) -> Vec<Proposal>;
        fn proposed_by(person: String) -> Vec<Proposal>;
        fn proposal(id: u64) -> Option<Proposal>;
        fn history(account: String) -> Vec<Closed>;
        /// How many of `role`'s proposals `person` can still approve.
        fn waiting_count(person: String, role: String) -> u32;
        /// The account's proposals that have the approvals they need and only wait to be sent.
        fn ready_of(account: String) -> Vec<Proposal>;
        fn ready_count(person: String, role: String) -> u32;
        fn send_outcome(account: String, person: String) -> Outcome;

        // ---- what accounts are called ----
        /// THE NAMES OF ACCOUNTS, for the app's own view. Each of
        /// `accounts` is an account's text as a page holds it: a name, or
        /// the text of a number (`#...`: how the reads above and the
        /// service say an account whose name does not fit its number).
        /// The answer is each one's NAME, in the same order, and it is the
        /// same whichever of its texts an account came as: so two texts
        /// are of one account exactly if their answers are equal. An
        /// account the host has no spelling for is answered as the text of
        /// its number; a text that is no account's, as it came. The host
        /// is asked for all of them together (one call for every 64
        /// accounts it has not named yet); the node is not asked.
        fn names(accounts: Vec<String>) -> Vec<String>;

        // ---- what is read live ----
        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against the schema the plugin publishes
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it, made from what the plugin holds, and it is answered again
        /// whenever that changes. For the app's own view.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        // ---- commands (the signed-in person's own transactions) ----
        /// True: the approvals needed are there now.
        fn approve(id: u64) -> bool;
        fn reject(id: u64, reason: String);
        fn withdraw(id: u64);
        /// `propose(account, [account -> setRecord(account, …)], reason, none)`. Answers the proposal's number.
        fn propose_set_record(account: String, members: Vec<Member>, needed: u8, control: u8, public: bool, lifetime: u32, reason: String) -> u64;

        /// `propose(account, [account -> inviteMembers(account, invites)], reason, none)`:
        /// each of `invites` is a member only once they accept. (`setRecord` adds no
        /// account.) Answers the proposal's number.
        fn propose_invite_members(account: String, invites: Vec<Invite>, reason: String) -> u64;

        /// The facts of the rule a new shared account's name follows.
        fn name_rule() -> NameRule;
        /// `newAccount(name, needed, control, invited)`: a shared account
        /// with the signed-in person as its only member, and membership
        /// invited to each of `invited`. `needed` and `control`: the
        /// approvals it is asked to need once enough have accepted.
        /// Answers the transaction's id.
        fn create(name: String, needed: u8, control: u8, invited: Vec<Invite>) -> String;
        /// The signed-in person accepts the invite of `account`.
        fn accept_invite(account: String);
        /// The signed-in person declines it.
        fn decline_invite(account: String);

        // ---- the auth plugin contract ----
        /// `account` (under this service) is to send `actions`; `parent`
        /// is the next account toward the person (empty: the person).
        fn wrap(account: String, parent: String, actions: Vec<Act>) -> Wrapped;
        fn render(action: Act) -> Rendered;
        fn working_on(account: String, action: Act) -> Working;
        /// The path of `account`'s own page on this service's site; empty:
        /// none (as [`Rendered::detail`]).
        fn page(account: String) -> String;
        fn level(account: String, person: String) -> String;

        // ---- the approval page's ----
        fn pending_wrap(id: String) -> Option<WrapAsk>;
        /// The person's word on a waiting send: propose it with this
        /// reason, open for `lifetime` seconds (0: the record's setting),
        /// or not at all.
        fn answer_wrap(id: String, send: bool, reason: String, lifetime: u32);

        // ---- the terminal view's ----
        /// The signed-in person's shared accounts, as the registry (`roles`) lists them.
        fn shared() -> Vec<Shared>;
    }
}

/// What the client plugin tells its views.
pub mod events {
    use super::*;

    interface! {
        pub trait Api = "auth-multi.events" {
            /// Who may act as `account` changed (the service's event 6,
            /// `MembersChanged`). The name and the argument are the roles
            /// contract's (notes/roles/auth-plugin-contract-calling.md):
            /// every auth service's client plugin says it so, and Home
            /// listens for it. Told for every change the plugin is sent,
            /// whoever made it and whoever is signed in.
            fn roles_members_changed(account: String);
        }
    }

    /// The argument record of the event: `{ account }`.
    pub type MembersChanged = api::args::roles_members_changed;
}
