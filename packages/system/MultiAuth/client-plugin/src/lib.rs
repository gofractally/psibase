//! `auth-multi`'s client plugin (gofractally/psibase#2536): see the
//! interface (`auth-multi-client-api`).
//!
//! It reads the service's own query service (`auth-multi+1`), sends the
//! service's own actions as the signed-in person, and answers the host
//! when a send unwinds through a shared account (`wrap`): the send
//! becomes a proposal that the next account toward the person makes.
//!
//! WHO MAY CALL (held at the top of each method, by the SENDER the broker
//! stamps; `callers` below, and `tests/callers.rs`):
//!
//! | methods                                                  | caller              |
//! |----------------------------------------------------------|---------------------|
//! | `login`                                                  | the host            |
//! | `may_act` `record` `awaiting` `proposals_of`             | the app's own view  |
//! | `proposed_by` `proposal` `history` `waiting_count`       | (page, terminal)    |
//! | `ready_of` `ready_count` `send_outcome` `names`          |                     |
//! | `approve` `reject` `withdraw` `propose_set_record`       | the app's own view  |
//! | `propose_invite_members`                                 | the app's own view  |
//! | `create` `accept_invite` `decline_invite`                | the app's own view  |
//! | `pending_wrap` `answer_wrap` `shared` `live`             | the app's own view  |
//! | `wrap` `render` `working_on` `page` `level`              | the host            |
//!
//! The app's own view: the chain of requests started in this app
//! (`origin`) AND its sender is a view. The host: the sender is the
//! broker itself. No method is for another app's plugin: `auth-multi+1`
//! answers each query only to the person it is about or to a member of
//! the account, and the plugin answers the same people's own page.
//!
//! THE ONE PLACE OF QUERY TEXT AND ANSWER PARSING of the calls is the
//! block below (`*_FIELDS`, `read_*`). The text is GraphQL; the service
//! answers pql, and the plugin's host compiles the text (no compiler is
//! linked here).
//!
//! ACCOUNTS AND THEIR NAMES (gofractally/psibase#2608, #2718, #2880). An
//! account is a NUMBER: the picture's members, approvals and invites, and
//! the user's own (`kept::me`), are held and compared by number, never by
//! their letters. A name is had only to WORD something, and from one
//! place, the runtime's (`psibase_client_plugin::names::kept`, shared by
//! every plugin: what is asked of the host, what is believed of its
//! answer, what is kept): `kept::written` inside `kept::worded_now`,
//! `kept::learn_of`. Nothing of it is this plugin's own.
//!
//! WHAT A PAGE WATCHES (`live`) is answered from the plugin's picture
//! (`picture`): the person's shared accounts and their open proposals,
//! read once and then kept by the service's events. The calls above it
//! each ask the node once, as before.

pub use auth_multi_client_api as api;

pub mod picture;
pub mod query;

use api::{
    Act, ApiHandler, Approval, Closed, Invite, Member, Method, NameRule, Outcome, Proposal, Record,
    Rejection, Rendered, Shared, Step, Working, WrapAsk, Wrapped,
};
use auth_multi_core::Standing;
use psibase::{AccountNumber, Action, Claim, MethodNumber};
use psibase_client_plugin::{envelope, host, kind, live::Live, method, names::kept, Error, Result};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;

struct AuthMulti;

// ------------------------------------------------- query text and parsing

pub const RECORD_FIELDS: &str = "account status members { account checker key level label } membersHidden invited { person level by } definedBy approvalsNeeded approvers public controlNeeded lifetime changes changed yourLevel";
pub const PROPOSAL_FIELDS: &str = "id account onBehalfOf pointsAt proposer reason proposed expires expired control approved { member when } rejected { member when reason } canStillApprove approvalsNeeded approvals complete steps { account have needed proposal } sentAs actions { sender service method rawData }";
pub const CLOSED_FIELDS: &str = "id account outcome by when proposer reason closeReason proposed control approved { member when } rejected { member when reason } methods { service method }";

/// The word of a level the service gives as a number.
fn auth_multi_level_word(level: u64) -> String {
    match level {
        1 => "view",
        2 => "propose",
        3 => "approve",
        _ => "none",
    }
    .to_string()
}

/// An account name, checked before it is put into a query or an action.
pub fn account(name: &str) -> Result<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|number| number.value != 0)
        .ok_or_else(|| Error::new(format!("{name:?} is not an account name")))
}

/// Whether two texts are of ONE ACCOUNT: by number (gofractally/psibase#2718
/// item 8). An account is said by its name (the host, a person) or as the
/// text of its number (the service), which for an account with a hashed
/// name are two texts. Text that is no account's is nobody's.
pub fn same_account(one: &str, other: &str) -> bool {
    matches!((account(one), account(other)), (Ok(a), Ok(b)) if a == b)
}

fn quoted(name: &str) -> Result<String> {
    account(name)?;
    Ok(format!("\"{name}\""))
}

fn bad(what: &str) -> Error {
    Error::new(format!("the shared-account service's answer: {what}"))
}

/// The `data` of an answer; a refusal is the service's sentence.
pub fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Error::new(
            error["message"]
                .as_str()
                .unwrap_or("the shared-account service refused")
                .to_string(),
        ));
    }
    if !value["data"].is_object() {
        return Err(bad("no data"));
    }
    Ok(value["data"].take())
}

fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_string()
}

fn number(value: &Value, name: &str) -> u64 {
    let v = &value[name];
    v.as_u64()
        .or_else(|| v.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or(0)
}

fn flag(value: &Value, name: &str) -> bool {
    value[name].as_bool().unwrap_or(false)
}

fn list<'a>(value: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    value[name].as_array().into_iter().flatten()
}

fn names(value: &Value, name: &str) -> Vec<String> {
    list(value, name)
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// Packed bytes as the service writes them in an answer: hex text.
pub fn unhex(text: &str) -> Result<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad("bytes that are not hex"));
    }
    Ok((0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is said of 32 zero bytes where a hash stands: in a claim they
/// mean "no code", so no key is checked by them. The node's list is
/// refused for such an entry by its reader in the same words.
pub const ZERO_HASH: &str = "32 zero bytes, which name no code";

/// A key's checker as the service answers it: the 32 bytes of the hash
/// of the code that checks the key (a list of 32 numbers in the answer's
/// text, as every list of bytes is there), and nothing for an account.
/// Empty: none. Anything else is no checker, and the record is not read:
/// text is never taken for a hash, a list of another length is none (the
/// first 8 numbers of one are no checker), and 32 ZERO BYTES are none (a
/// record cannot hold them for a key: they name no code).
fn read_checker(value: &Value) -> Result<Vec<u8>> {
    match value {
        Value::Null => Ok(Vec::new()),
        Value::Array(bytes) if bytes.len() == 32 => {
            let hash = bytes
                .iter()
                .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| bad("a checker that is not 32 bytes"))?;
            if hash == [0; 32] {
                return Err(bad(&format!("a checker of {ZERO_HASH}")));
            }
            Ok(hash)
        }
        _ => Err(bad("a checker that is not 32 bytes")),
    }
}

/// The record as the service answers it. A key's checker is its 32 bytes;
/// no name is given to it here ([`name_checkers`] does that, for a page).
pub fn read_record(value: &Value) -> Result<Record> {
    let mut members = Vec::new();
    for m in list(value, "members") {
        let member = Member {
            account: text(m, "account"),
            checker: read_checker(&m["checker"])?,
            checker_account: None,
            key: unhex(m["key"].as_str().unwrap_or_default())?,
            level: text(m, "level"),
            label: text(m, "label"),
        };
        // A key has both, an account neither: half a key is not shown as anything.
        if member.checker.is_empty() != member.key.is_empty() {
            return Err(bad("a key without its checker, or a checker without a key"));
        }
        members.push(member);
    }
    Ok(Record {
        account: text(value, "account"),
        status: text(value, "status"),
        members,
        members_hidden: flag(value, "membersHidden"),
        invited: list(value, "invited")
            .map(|invite| api::InvitedPerson {
                account: text(invite, "person"),
                level: auth_multi_level_word(number(invite, "level")),
                by: text(invite, "by"),
            })
            .collect(),
        defined_by: text(value, "definedBy"),
        approvals_needed: number(value, "approvalsNeeded") as u32,
        approvers: number(value, "approvers") as u32,
        public: flag(value, "public"),
        control_needed: number(value, "controlNeeded") as u32,
        lifetime: number(value, "lifetime") as u32,
        changes: number(value, "changes") as u32,
        changed: text(value, "changed"),
        your_level: text(value, "yourLevel"),
    })
}

fn read_approvals(value: &Value) -> Vec<Approval> {
    list(value, "approved")
        .map(|a| Approval {
            member: text(a, "member"),
            when: text(a, "when"),
        })
        .collect()
}

fn read_rejections(value: &Value) -> Vec<Rejection> {
    list(value, "rejected")
        .map(|r| Rejection {
            member: text(r, "member"),
            when: text(r, "when"),
            reason: text(r, "reason"),
        })
        .collect()
}

pub fn read_proposal(value: &Value) -> Result<Proposal> {
    let mut actions = Vec::new();
    for a in list(value, "actions") {
        actions.push(Act {
            sender: text(a, "sender"),
            service: text(a, "service"),
            method: text(a, "method"),
            data: unhex(a["rawData"].as_str().unwrap_or_default())?,
        });
    }
    let id = number(value, "id");
    if id == 0 || text(value, "account").is_empty() {
        return Err(bad("a proposal with no number or no account"));
    }
    Ok(Proposal {
        id,
        account: text(value, "account"),
        on_behalf_of: names(value, "onBehalfOf"),
        points_at: number(value, "pointsAt"),
        proposer: text(value, "proposer"),
        reason: text(value, "reason"),
        proposed: text(value, "proposed"),
        expires: text(value, "expires"),
        expired: flag(value, "expired"),
        control: flag(value, "control"),
        approved: read_approvals(value),
        rejected: read_rejections(value),
        can_still_approve: names(value, "canStillApprove"),
        approvals_needed: number(value, "approvalsNeeded") as u32,
        approvals: number(value, "approvals") as u32,
        complete: flag(value, "complete"),
        steps: list(value, "steps")
            .map(|s| Step {
                account: text(s, "account"),
                have: number(s, "have") as u32,
                needed: number(s, "needed") as u32,
                proposal: number(s, "proposal"),
            })
            .collect(),
        sent_as: text(value, "sentAs"),
        cautions: actions.iter().filter_map(caution).collect(),
        actions,
    })
}

pub fn read_proposals(value: &Value) -> Result<Vec<Proposal>> {
    value
        .as_array()
        .ok_or_else(|| bad("no list of proposals"))?
        .iter()
        .map(read_proposal)
        .collect()
}

/// The proposals of an answer, for a view: what each warns of
/// ([`caution`]) is a sentence of this plugin's that names an account, so
/// it is worded as every such sentence is ([`kept::worded_now`]): the
/// host is asked once for the accounts it has not named yet.
async fn proposals_worded(value: &Value) -> Result<Vec<Proposal>> {
    kept::worded_now(|| read_proposals(value)).await?
}

pub fn read_closed(value: &Value) -> Closed {
    Closed {
        id: number(value, "id"),
        account: text(value, "account"),
        outcome: text(value, "outcome"),
        by: text(value, "by"),
        when: text(value, "when"),
        proposer: text(value, "proposer"),
        reason: text(value, "reason"),
        close_reason: text(value, "closeReason"),
        proposed: text(value, "proposed"),
        control: flag(value, "control"),
        approved: read_approvals(value),
        rejected: read_rejections(value),
        methods: list(value, "methods")
            .map(|m| Method {
                service: text(m, "service"),
                method: text(m, "method"),
            })
            .collect(),
    }
}

/// HOW WHOEVER ASKS STANDS, as the service answered it: the `field` of
/// the `data` of an answer to `standing(account)` or
/// `proposalStanding(id)`. None: it says none of the five words.
pub fn standing_said(data: &Value, field: &str) -> Option<Standing> {
    data[field].as_str().and_then(Standing::of_word)
}

/// What a read that was NOT ANSWERED comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAnswered {
    /// The service does not show it to whoever asks: they are not one of
    /// the account's people. (Of a proposal: or it is not open.)
    NotMember,
    /// The service holds no record of the account.
    NoRecord,
}

/// WHAT A READ THAT WAS NOT ANSWERED COMES TO, BY THE SERVICE'S OWN WORD.
/// `failed`: what the read failed with. `standing`: the service's answer
/// to how whoever asks stands to the thing ([`standing_said`]), or what
/// asking that failed with.
///
/// NO WORDS ARE READ FOR WHAT THEY SAY. The refusal's sentence was looked
/// for in the failure, and where it was found the read answered "nothing
/// here for you". But the service said that one sentence where nobody was
/// signed in too, and any failure can carry the phrase: a run that failed
/// then read as "not shown". Only the service's ANSWER makes a read none:
/// `not-member` and `no-record`. Where it says nobody is signed in, that
/// is the failure, of its own kind. Everything else is `failed`, as it
/// came: also where the service says the thing IS shown, and it did not
/// come.
pub fn not_answered(failed: Error, standing: Result<Option<Standing>>) -> Result<NotAnswered> {
    match standing {
        Ok(Some(Standing::NotMember)) => Ok(NotAnswered::NotMember),
        Ok(Some(Standing::NoRecord)) => Ok(NotAnswered::NoRecord),
        Ok(Some(Standing::NoSession)) => Err(Error::of(
            kind::NOT_SIGNED_IN,
            "the shared-account service was asked with nobody signed in",
        )),
        _ => Err(failed),
    }
}

async fn ask(query: String) -> Result<Value> {
    data(&host::query(query).await?)
}

// ------------------------------------------------------- packed actions

/// `auth-multi`'s member as the action `setRecord` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedMember {
    pub account: Option<AccountNumber>,
    pub key: Option<Claim>,
    pub level: u8,
    pub label: String,
}

pub fn level_number(word: &str) -> Result<u8> {
    match word {
        "view" => Ok(1),
        "propose" => Ok(2),
        "approve" => Ok(3),
        _ => Err(Error::new(format!("{word:?} is not a level"))),
    }
}

/// A member's key as the record keeps it: a claim that names the key's
/// checker BY ITS HASH. The 32 bytes of `checker` go into the claim as
/// they are: they are its first member, `verifier`. THE LIBRARY'S
/// DEFINITION, and no copy of it: this plugin links the library already.
pub use psibase::key_claim;

/// Whether `member` is a NEW key: a key handed in with no checker.
pub fn is_new_key(member: &Member) -> bool {
    member.account.is_empty() && member.checker.is_empty() && !member.key.is_empty()
}

/// EVERY NEW KEY OF `members` IS GIVEN ITS CHECKER: the hash of the code
/// that the default checker account of the key's type holds now, by
/// `checkers` (the node's list, as the library read it). The rule is the
/// library's one function for a key that no auth service has stored yet
/// (`psibase::Checkers::for_key`: the `credentials` and `auth-recover`
/// plugins form their claims by it). It is called here, and there is no
/// copy of it.
///
/// A KEY THAT CAME WITH A CHECKER STAYS AS IT WAS READ: it is not touched,
/// whatever the list says of its type (the service takes a key under
/// other 32 bytes for a new key, and a key moved to the code its checker
/// account holds now can never be given back the hash it had). Where the
/// list has no checker for a new key, nothing is settled: the words say
/// why, and no hash is made up.
pub fn settle_new_keys(members: &mut [Member], checkers: &psibase::Checkers) -> Result<()> {
    let mut settled = Vec::new();
    for (at, member) in members.iter().enumerate() {
        if !is_new_key(member) {
            continue;
        }
        let checker = checkers
            .for_key(&member.key)
            .map_err(|why| Error::new(format!("a new key cannot be made a member: {why}")))?;
        settled.push((at, checker));
    }
    for (at, checker) in settled {
        members[at].checker = checker.to_vec();
    }
    Ok(())
}

/// A member as `setRecord` takes it. An account has no key and no checker.
/// A key has both: its checker is exactly the 32 bytes of a hash, handed in
/// as bytes (a key that stays) or given to it from the node's list before
/// this ([`settle_new_keys`]: a new key). Anything else is refused here,
/// in words a person can act on, and nothing is sent.
///
/// `checker_account` IS NOT READ HERE, whether it is there or not and
/// whatever it says: it is a name for showing, a page does not hand it
/// back, and no hash is made of a name.
pub fn packed_member(member: &Member) -> Result<PackedMember> {
    let level = level_number(&member.level)?;
    let key = match (
        member.account.is_empty(),
        member.checker.is_empty(),
        member.key.is_empty(),
    ) {
        (false, true, true) => None,
        (false, _, _) => {
            return Err(Error::new(format!(
                "{} is listed as an account and as a key: a member is one of the two",
                member.account
            )))
        }
        (true, true, true) => {
            return Err(Error::new(
                "a member is an account or a key, and this one is neither",
            ))
        }
        (true, true, false) => return Err(Error::new(
            "a key was listed without its checker: the 32 bytes that name the code that checks it",
        )),
        (true, false, true) => return Err(Error::new("a checker was listed without a key")),
        (true, false, false) => {
            let checker: psibase::Checksum256 =
                member.checker.as_slice().try_into().map_err(|_| {
                    Error::new(format!(
                        "a key's checker is 32 bytes, and this one is {}",
                        member.checker.len()
                    ))
                })?;
            if checker == [0; 32] {
                return Err(Error::new(format!("a key's checker is {ZERO_HASH}")));
            }
            Some(key_claim(&checker, &member.key))
        }
    };
    Ok(PackedMember {
        account: match key {
            Some(_) => None,
            None => Some(account(&member.account)?),
        },
        key,
        level,
        label: member.label.clone(),
    })
}

// ------------------------------------------------ a key's checker, by name
//
// A KEY'S CHECKER IS A HASH: the hash of the code that checks the key's
// signatures, whole (doc/consensus/claims-build.md, H.2). It is read,
// held and handed on as those 32 bytes. A hash is no account's number
// and is never written as a name.
//
// What a person is SHOWN is the account that holds that code now, where
// one of the chain's checker accounts does. The node lists them
// (`GET /common/checkers`: an account's number and the hash of its code,
// 40 bytes each). The name is looked up there by the hash, and is for
// showing only.

/// The account of `checkers` (the node's list, as the library read it)
/// that holds the code of the hash `checker` now: the first entry with
/// that hash, in the list's order (two accounts may hold the same code).
/// None: no entry has it (the key is checked by code that no checker
/// account holds any more), or `checker` is no hash (not 32 bytes).
pub fn checker_account(checkers: &psibase::Checkers, checker: &[u8]) -> Option<AccountNumber> {
    checkers
        .entries()
        .iter()
        .find(|entry| entry.code_hash.as_slice() == checker)
        .map(|entry| entry.account)
}

/// Each key of `members` is given the name of the account that holds its
/// checker's code now (`Member::checker_account`: for showing only); empty
/// where none does. An account's is empty. Every member has the name
/// afterwards, as a page is answered it; whatever it came with is gone.
pub fn name_checkers(members: &mut [Member], checkers: &psibase::Checkers) {
    for member in members {
        member.checker_account = Some(
            checker_account(checkers, &member.checker)
                .map_or_else(String::new, |account| account.to_string()),
        );
    }
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`).
///
/// The host hands over the bytes of the node's answer and reads nothing
/// of them (`host::key_checkers`: one request a call, as nobody, nothing
/// kept). They have ONE reader, the crate `psibase_checker_list`; the
/// library's `psibase::Checkers::of_bytes`, which this plugin links, is
/// that reader with the library's types. It is called here, and nothing
/// else in this plugin reads those bytes.
///
/// A call that fails (the node could not be read; a host without the
/// call) fails this in the call's own words, and an answer the reader
/// refuses fails it in the reader's: then a record with a key is not
/// answered, and no key's checker is shown under a guessed name, or as if
/// no account held its code.
async fn current_checkers() -> Result<psibase::Checkers> {
    let answer = host::key_checkers().await?;
    psibase::Checkers::of_bytes(&answer).map_err(|why| {
        Error::new(format!(
            "the node's list of this chain's checkers cannot be read: {why}"
        ))
    })
}

/// THE RULE OF A NEW SHARED ACCOUNT'S NAME, as the services enforce it on
/// `auth-multi::newAccount` -> `accounts::newAccount` (the sender there is
/// a service, and the name is not preapproved): a name of 8 characters at
/// least and 24 at most, of these characters, not `x-...`
/// (packages/system/Accounts/service-rs, `create_account`).
///
/// ONE THING OF THAT RULE IS NO FACT OF THIS LIST: `newAccount` takes the
/// account's NUMBER, and `accounts` makes the account by the text of that
/// number, so a name its number does not give back (a hashed name: `#...`,
/// "invalid account name" there) cannot be made this way, whatever its
/// length. `new_account_args` refuses it before anything is sent
/// ([`name_is_given_back`]). Most names of 11 characters or more are such.
pub fn name_rule() -> NameRule {
    NameRule {
        min: 8,
        max: 24,
        allowed: "abcdefghijklmnopqrstuvwxyz0123456789-".to_string(),
        firstLetter: false,
        lastHyphen: false,
        digit: false,
        reserved: vec!["x-".to_string(), "-".to_string()],
        doubleHyphen: false,
    }
}

/// Whether `name` can be a new account's name by the facts of `rule`.
pub fn name_fits(rule: &NameRule, name: &str) -> bool {
    let length = name.chars().count();
    name.chars().all(|c| rule.allowed.contains(c))
        && length >= rule.min as usize
        && length <= rule.max as usize
        && !rule.reserved.iter().any(|p| name.starts_with(p.as_str()))
        && (!rule.firstLetter || name.starts_with(|c: char| c.is_ascii_lowercase()))
        && (rule.lastHyphen || !name.ends_with('-'))
        && (rule.doubleHyphen || !name.contains("--"))
        && (!rule.digit || name.contains(|c: char| c.is_ascii_digit()))
}

/// Whether the number of the account `name` gives the name back: what
/// `accounts::newAccount(number)` can make. (A hashed name is kept whole
/// only by `accounts::newNamed`, which `auth-multi::newAccount` does not
/// call.)
pub fn name_is_given_back(name: &str) -> bool {
    account(name).is_ok_and(|number| number.to_string() == name)
}

/// One person a new account invites, as `newAccount` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedInvited {
    pub person: AccountNumber,
    pub level: u8,
}

/// The arguments of `newAccount(name, needed, control, invited)`. Checked
/// here as the service checks them, so that what cannot pass is not sent:
/// nobody twice, not the maker, and numbers from 1 to the maker plus the
/// invited who may approve.
pub fn new_account_args(
    maker: &str,
    name: &str,
    needed: u8,
    control: u8,
    invited: &[Invite],
) -> Result<Vec<u8>> {
    if !name_fits(&name_rule(), name) {
        return Err(Error::new(format!(
            "{name:?} cannot be a new account's name"
        )));
    }
    if !name_is_given_back(name) {
        return Err(Error::new(format!(
            "A shared account cannot be named {name} yet. Try a shorter or simpler name."
        )));
    }
    // (By number: the maker is who is signed in, said by name; somebody invited may be said as the text of a number.)
    let (maker, made) = (account(maker)?, account(name)?);
    let mut packed: Vec<PackedInvited> = Vec::new();
    for one in invited {
        let person = account(&one.person)?;
        if person == maker || person == made || packed.iter().any(|p| p.person == person) {
            return Err(Error::new(format!("{} is named twice", one.person)));
        }
        packed.push(PackedInvited {
            person,
            level: level_number(&one.level)?,
        });
    }
    let approvers = packed.iter().filter(|p| p.level == 3).count();
    if !auth_multi_core::may_be_wanted(needed, control, approvers) {
        return Err(Error::new(
            "the approvals needed are from 1 to the number who may approve",
        ));
    }
    Ok(psio::to_pssz(&(made, needed, control, packed)))
}

/// One person an account invites, as `inviteMembers` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedInvite {
    pub person: AccountNumber,
    pub level: u8,
    pub label: String,
}

/// The arguments of `inviteMembers(account, invites)`. Checked here as
/// the service checks them: somebody, nobody twice, not the account.
pub fn invite_members_args(account_name: &str, invites: &[Invite]) -> Result<Vec<u8>> {
    if invites.is_empty() {
        return Err(Error::new("nobody is invited"));
    }
    let role = account(account_name)?;
    let mut packed: Vec<PackedInvite> = Vec::new();
    for one in invites {
        let person = account(&one.person)?;
        if person == role || packed.iter().any(|p| p.person == person) {
            return Err(Error::new(format!("{} is named twice", one.person)));
        }
        packed.push(PackedInvite {
            person,
            level: level_number(&one.level)?,
            label: String::new(),
        });
    }
    Ok(psio::to_pssz(&(role, packed)))
}

/// An action as the chain keeps one.
pub fn chain_action(act: &Act) -> Result<Action> {
    Ok(Action {
        sender: account(&act.sender)?,
        service: account(&act.service)?,
        method: MethodNumber::from(act.method.as_str()),
        rawData: act.data.clone().into(),
    })
}

/// The arguments of `propose(account, actions, reason, lifetime)`.
pub fn propose_args(
    account_name: &str,
    actions: &[Act],
    reason: &str,
    lifetime: Option<u32>,
) -> Result<Vec<u8>> {
    let role = account(account_name)?;
    let mut list = Vec::new();
    for act in actions {
        // (By number: the account and an action's sender may each be said by name or as the text of a number.)
        if account(&act.sender)? != role {
            return Err(Error::new(format!(
                "a proposal's actions are sent by the account: {} is not {account_name}",
                act.sender
            )));
        }
        list.push(chain_action(act)?);
    }
    Ok(psio::to_pssz(&(role, list, reason.to_string(), lifetime)))
}

/// The arguments of `setRecord(account, members, needed, control, public, lifetime)`.
pub fn set_record_args(
    account_name: &str,
    members: &[Member],
    needed: u8,
    control: u8,
    public: bool,
    lifetime: u32,
) -> Result<Vec<u8>> {
    let packed: Vec<PackedMember> = members.iter().map(packed_member).collect::<Result<_>>()?;
    Ok(psio::to_pssz(&(
        account(account_name)?,
        packed,
        needed,
        control,
        public,
        lifetime,
    )))
}

/// What `working(account, hash)` is asked with: 64 hex digits of
/// sha256(service ‖ method ‖ arguments), the two names as their numbers,
/// least significant byte first.
pub fn action_hash(act: &Act) -> Result<String> {
    let mut bytes = account(&act.service)?.value.to_le_bytes().to_vec();
    bytes.extend_from_slice(&MethodNumber::from(act.method.as_str()).value.to_le_bytes());
    bytes.extend_from_slice(&act.data);
    Ok(hex(psibase::sha256(&bytes).as_ref()))
}

// ---------------------------------------------------------------- render

/// A method's name in the service's own spelling. An action about to be sent names its method so ("setRecord");
/// an action READ BACK FROM THE CHAIN names it as the chain keeps it: letters only, in small ("setrecord"), or
/// for a long name a number's text ("sendPreApproved"). They are the same method when the chain's number of
/// both is the same, which is what is compared here. A name that is none of these is given back as it came.
pub fn method_name(method: &str) -> String {
    const KNOWN: [&str; 15] = [
        "newAccount",
        "inviteMembers",
        "acceptInvite",
        "declineInvite",
        "withdrawInvite",
        "propose",
        "approve",
        "reject",
        "withdraw",
        "sendPreApproved",
        "setRecord",
        "setDefiner",
        "refresh",
        "setAuthServ",
        "runAs",
    ];
    let number = MethodNumber::from(method);
    KNOWN
        .iter()
        .find(|known| MethodNumber::from(**known) == number)
        .map_or_else(|| method.to_string(), |known| known.to_string())
}
/// An account a line names, AS A PERSON READS IT: its name
/// ([`kept::written`]). Whoever words a line does so inside
/// [`kept::worded_now`], which has the host name the accounts whose
/// numbers do not give their names back, for the whole line together; an
/// account the host has no name for is the text of its number.
fn called(account: AccountNumber) -> String {
    kept::written(account.value)
}

/// The same for an account handed as a text (a name, or the text of a
/// number); a text that is no account's is said as it came.
fn named(text: &str) -> String {
    kept::number_of(text).map_or_else(|| text.to_string(), kept::written)
}

/// The line of an action a proposal holds: its service and its method
/// (`api::plain_line`). The service is said by its name ([`called`]). The
/// method is said by this service's own spelling where it is this
/// service's ([`method_name`]), and by the text of its number otherwise;
/// where that text is no name, the service alone.
pub fn sends_line(action: &Action) -> String {
    let service = called(action.service);
    let method = action.method.to_string();
    if action.service.to_string() == api::SERVICE {
        api::plain_line(&service, &method_name(&method))
    } else {
        api::plain_line(&service, &method)
    }
}

/// What one of this service's own actions says, in at most 60 characters.
/// The accounts it names are said by name ([`called`]).
pub fn headline(act: &Act) -> String {
    let short = |text: String| -> String {
        if text.chars().count() <= 60 {
            text
        } else {
            let cut: String = text.chars().take(59).collect();
            format!("{cut}…")
        }
    };
    let id = || psio::from_pssz::<(u64,)>(&act.data).ok().map(|(id,)| id);
    short(match method_name(&act.method).as_str() {
        "propose" => {
            match psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&act.data) {
                Ok((role, actions, _, _)) if actions.len() == 1 => {
                    format!("Propose to {}: {}", called(role), sends_line(&actions[0]))
                }
                Ok((role, actions, _, _)) => {
                    format!("Propose to {}: {} actions", called(role), actions.len())
                }
                Err(_) => "Propose something to a shared account".to_string(),
            }
        }
        "approve" => match id() {
            Some(id) => format!("Approve proposal {id}"),
            None => "Approve a proposal".to_string(),
        },
        "reject" => match psio::from_pssz::<(u64, String)>(&act.data) {
            Ok((id, _)) => format!("Reject proposal {id}"),
            Err(_) => "Reject a proposal".to_string(),
        },
        "withdraw" => match id() {
            Some(id) => format!("Withdraw proposal {id}"),
            None => "Withdraw a proposal".to_string(),
        },
        "sendPreApproved" => match id() {
            Some(id) => format!("Send approved proposal {id}"),
            None => "Send an approved proposal".to_string(),
        },
        "setRecord" => {
            match psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(
                &act.data,
            ) {
                // (A record that is public says so in its one line too: where only this line is shown, an
                // approver still reads the word. What it opens is `cautions`.)
                Ok((role, members, needed, _, public, _)) => {
                    let approvers = members.iter().filter(|m| m.level == 3).count();
                    format!(
                        "Change who controls {}: {needed} of {approvers}, {} listed{}",
                        called(role),
                        members.len(),
                        if public { ", public" } else { "" }
                    )
                }
                Err(_) => "Change who controls a shared account".to_string(),
            }
        }
        "setDefiner" => "Change which service names the members".to_string(),
        "newAccount" => {
            match psio::from_pssz::<(AccountNumber, u8, u8, Vec<PackedInvited>)>(&act.data) {
                Ok((name, needed, _, invited)) => format!(
                    "Make the shared account {}: {needed} to approve, {} invited",
                    called(name),
                    invited.len()
                ),
                Err(_) => "Make a shared account".to_string(),
            }
        }
        "inviteMembers" => match psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data) {
            Ok((role, invites)) => match &invites[..] {
                [one] => format!("Invite {} to {}", called(one.person), called(role)),
                many => format!("Invite {} people to {}", many.len(), called(role)),
            },
            Err(_) => "Invite somebody to a shared account".to_string(),
        },
        "acceptInvite" => match psio::from_pssz::<(AccountNumber,)>(&act.data) {
            Ok((role,)) => format!("Join {}", called(role)),
            Err(_) => "Join a shared account".to_string(),
        },
        "declineInvite" => match psio::from_pssz::<(AccountNumber,)>(&act.data) {
            Ok((role,)) => format!("Decline to join {}", called(role)),
            Err(_) => "Decline to join a shared account".to_string(),
        },
        "withdrawInvite" => match psio::from_pssz::<(AccountNumber, AccountNumber)>(&act.data) {
            Ok((role, person)) => format!(
                "Take back the invitation of {} to {}",
                called(person),
                called(role)
            ),
            Err(_) => "Take back an invitation".to_string(),
        },
        "refresh" => "Tell the registry who the members are".to_string(),
        other => format!("auth-multi · {other}"),
    })
}

/// What an approver must be told about one action beyond its headline; none for most. A `setRecord` of this
/// service whose record is public: what public opens (`api::PUBLIC_MEANS`), whether the account was public
/// before or not (the action holds the whole record that would be; the warning is of that record). The account
/// is said by name ([`called`]).
pub fn caution(act: &Act) -> Option<String> {
    if act.service != api::SERVICE || method_name(&act.method) != "setRecord" {
        return None;
    }
    let (role, _, _, _, public, _) =
        psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(&act.data).ok()?;
    public.then(|| format!("{} would be public. {}", called(role), api::PUBLIC_MEANS))
}

/// Where this service's page for an account is, on its own site.
pub fn page_of(account_name: &str, tab: &str) -> String {
    format!("/#/{account_name}/{tab}")
}

/// Whether a text is a name the page's address takes: a small letter, then
/// small letters, digits and `-`, 24 at the most (the page's own rule, and
/// the host's for an account in an address). None of these needs escaping
/// in an address. The text of a number that gives no name (`#...`) and a
/// numbered account's (`name+3`) are not such names.
fn is_address_name(name: &str) -> bool {
    let mut letters = name.bytes();
    name.len() <= 24
        && letters.next().is_some_and(|b| b.is_ascii_lowercase())
        && letters.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// THE ADDRESS OF AN ACCOUNT'S PAGE, for an account held as its number:
/// written with the account's NAME ([`kept::written`]; worded inside
/// [`kept::worded_now`]), which is what the page's address takes. EMPTY:
/// NONE. An account the host has no name for, or whose name the address
/// does not take, gets no address rather than one that opens nothing.
pub fn address_of(account: u64, tab: &str) -> String {
    let name = kept::written(account);
    if is_address_name(&name) {
        page_of(&name, tab)
    } else {
        String::new()
    }
}

// ------------------------------------------------------------------ wrap

/// A send that waits for the person's word, and what they said.
#[derive(Debug, Clone)]
struct Waiting {
    ask: WrapAsk,
    /// None: not said yet. Some(None): not to be sent. Some(Some((reason, lifetime))).
    said: Option<Option<(String, u32)>>,
}

thread_local! {
    static WAITING: RefCell<BTreeMap<String, Waiting>> = const { RefCell::new(BTreeMap::new()) };
}

/// The name a waiting send is kept under: the same send asked again is
/// the same request.
pub fn wrap_id(account_name: &str, proposer: &str, actions: &[Act]) -> String {
    let mut bytes = Vec::new();
    for part in [account_name, proposer] {
        bytes.extend_from_slice(part.as_bytes());
        bytes.push(0);
    }
    bytes.extend_from_slice(&psio::to_pssz(&actions.to_vec()));
    hex(&psibase::sha256(&bytes).as_ref()[..12])
}

/// What is said where an account's record could not be read while its
/// send was wrapped (`WrapAsk::unread`, `Wrapped::reason`): `why` is the
/// words that read failed with.
pub fn record_unread(account_name: &str, why: &str) -> String {
    format!("{account_name}'s record could not be read: {why}")
}

/// What is said there where the record WAS ANSWERED and cannot be read (a
/// member that is half a key, a checker that is no id): `why` is what of
/// it. NOT THE SENTENCE OF A READ THAT FAILED, whatever `why` says: a read
/// that failed may go well the next time, and this record comes again as
/// it is.
pub fn record_broken(account_name: &str, why: &str) -> String {
    format!("{account_name}'s record was answered and cannot be read: {why}")
}

/// What is said there where the service has no record of the account.
pub fn no_record(account_name: &str) -> String {
    format!("The shared-account service has no record of {account_name}.")
}

/// What the proposer sends instead: one `propose`, the proposer's own.
/// (An Approve member's proposal carries its approval.) `reason` is the
/// person's, for the proposal. What could not be read while the send was
/// wrapped (`ask.unread`) goes with the answer, as `Wrapped::reason`.
pub fn wrapped(ask: &WrapAsk, reason: &str, lifetime: u32) -> Result<Wrapped> {
    Ok(Wrapped {
        kind: "parent-actions".to_string(),
        actions: vec![Act {
            sender: ask.proposer.clone(),
            service: api::SERVICE.to_string(),
            method: "propose".to_string(),
            data: propose_args(
                &ask.account,
                &ask.actions,
                reason,
                (lifetime != 0).then_some(lifetime),
            )?,
        }],
        reason: ask.unread.clone(),
    })
}

pub fn refused(reason: impl Into<String>) -> Wrapped {
    Wrapped {
        kind: "refused".to_string(),
        reason: reason.into(),
        ..Wrapped::default()
    }
}

/// What a level means for a send, before anybody is asked: a refusal's
/// words, or nothing.
pub fn level_refusal(level: &str, account_name: &str) -> Option<String> {
    match level {
        "propose" | "approve" => None,
        "view" => Some(format!("You can view {account_name} but not act for it.")),
        _ => Some(format!("You are not one of the people of {account_name}.")),
    }
}

// --------------------------------------------------------------- callers

/// The service's own pages, and nobody else.
fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the shared account's own page"))
}

/// The host (the broker itself), and nobody else.
fn host_only() -> Result<()> {
    if host::sender() == envelope::HOST {
        return Ok(());
    }
    Err(Error::new("this is for the host"))
}

// ----------------------------------------------------------------- reads
//
// The two queries that more than one method makes: each method holds its
// own caller rule, then asks here.

async fn may_act_of(role: &str, person: &str) -> Result<String> {
    let d = ask(format!(
        "query {{ mayAct(role: {}, person: {}) }}",
        quoted(role)?,
        quoted(person)?
    ))
    .await?;
    Ok(text(&d, "mayAct"))
}

/// The record of `account` AS THE SERVICE ANSWERED IT (not read yet:
/// [`read_record`] does that), or why the service does not answer it to
/// whoever is signed in ([`not_answered`]: by its own word, asked where
/// the record did not come). A read that failed is the error.
async fn record_asked(account: &str) -> Result<std::result::Result<Value, NotAnswered>> {
    let name = quoted(account)?;
    match ask(format!(
        "query {{ record(account: {name}) {{ {RECORD_FIELDS} }} }}"
    ))
    .await
    {
        Ok(d) => Ok(Ok(d["record"].clone())),
        Err(failed) => {
            let standing = ask(format!("query {{ standing(account: {name}) }}"))
                .await
                .map(|d| standing_said(&d, "standing"));
            not_answered(failed, standing).map(Err)
        }
    }
}

/// The record of `account`, read; or why the service does not answer it
/// ([`record_asked`]).
async fn record_of(account: &str) -> Result<std::result::Result<Record, NotAnswered>> {
    match record_asked(account).await? {
        Ok(answered) => Ok(Ok(read_record(&answered)?)),
        Err(none) => Ok(Err(none)),
    }
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(
            kind::NOT_SIGNED_IN,
            "sign in to act for a shared account",
        ));
    }
    Ok(user)
}

async fn one(method: MethodNumber, data: Vec<u8>) -> Result<host::Applied> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    transaction.submit().await
}

/// The person's answer to the invite of `account`: one action, theirs.
async fn answer_invite(account_name: &str, accepted: bool) -> Result<()> {
    signed_in()?;
    // (The account as the page names it, a name or the text of a number: held and sent as its number.)
    let role = account(account_name)?;
    let data = psio::to_pssz(&(role,));
    let change = picture::begin_answer(role.value, accepted);
    match one(
        if accepted {
            method!("acceptInvite")
        } else {
            method!("declineInvite")
        },
        data,
    )
    .await
    {
        Ok(applied) => picture::confirm_answer(
            change,
            role.value,
            accepted,
            kept::me(),
            applied.block.map(|block| block.number),
        ),
        Err(e) => {
            picture::drop_pending(change);
            return Err(e);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- events

/// Which of the service's events says that an account's members changed
/// (`auth-multi`'s `Event::MembersChanged`).
pub const MEMBERS_CHANGED_EVENT: u8 = 6;

/// An event's body as a subscriber is sent it: the NUMBER of the account
/// whose members changed, if it is `service`'s member-change event. Who was
/// added or removed is not read: the event is told for every change that
/// arrives, whoever it concerns and whoever is signed in.
pub fn members_changed(body: &[u8], service: u64) -> Option<u64> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service || index != MEMBERS_CHANGED_EVENT {
        return None;
    }
    event_wire::bytes::Reader(data).u64()
}

/// What the plugin tells its views for the events of one update: one
/// `roles_members_changed` per member change in it, in order. The account
/// is told by its NAME (`kept::written`: for an account whose number does
/// not give its name back, the spelling the host gave; whoever tells has it
/// asked first, `picture::follow`).
pub fn to_tell(events: &[Vec<u8>], service: u64) -> Vec<api::events::MembersChanged> {
    events
        .iter()
        .filter_map(|body| members_changed(body, service))
        .map(|account| api::events::MembersChanged {
            account: kept::written(account),
        })
        .collect()
}

fn tell(event: api::events::MembersChanged) {
    api::events::api::Proxy(psibase_client_plugin::Notify::views())
        .roles_members_changed(event.account);
}

impl ApiHandler for AuthMulti {
    /// The broker signs the plugin in when a view of the app is opened
    /// (a page, the terminal, or the dock with nothing asked): the
    /// service's events are followed from then on.
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        host_only()?;
        WAITING.with(|w| w.borrow_mut().clear());
        picture::start();
        Ok(())
    }

    // ---- reads ----

    async fn may_act(&self, role: String, person: String) -> Result<String> {
        own_view_only()?;
        may_act_of(&role, &person).await
    }

    async fn record(&self, account: String) -> Result<Option<Record>> {
        own_view_only()?;
        // (None: there is nothing here for whoever asks, by the service's
        // own word: no record, or not one of its people.)
        let Ok(mut record) = record_of(&account).await? else {
            return Ok(None);
        };
        // A key's checker is shown by the name of the account that holds
        // its code now. The node's list is asked only where the record has
        // a key; where it cannot be read, the record is not shown with a
        // name missing as if no account held the code.
        let checkers = if record.members.iter().any(|m| !m.checker.is_empty()) {
            current_checkers().await?
        } else {
            psibase::Checkers::default()
        };
        name_checkers(&mut record.members, &checkers);
        Ok(Some(record))
    }

    async fn awaiting(&self, person: String) -> Result<Vec<Proposal>> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ awaiting(person: {}) {{ {PROPOSAL_FIELDS} }} }}",
            quoted(&person)?
        ))
        .await?;
        proposals_worded(&d["awaiting"]).await
    }

    async fn proposals_of(&self, account: String) -> Result<Vec<Proposal>> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ proposalsOf(account: {}) {{ {PROPOSAL_FIELDS} }} }}",
            quoted(&account)?
        ))
        .await?;
        proposals_worded(&d["proposalsOf"]).await
    }

    async fn proposed_by(&self, person: String) -> Result<Vec<Proposal>> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ proposedBy(person: {}) {{ {PROPOSAL_FIELDS} }} }}",
            quoted(&person)?
        ))
        .await?;
        proposals_worded(&d["proposedBy"]).await
    }

    async fn proposal(&self, id: u64) -> Result<Option<Proposal>> {
        own_view_only()?;
        match ask(format!(
            "query {{ proposal(id: {id}) {{ {PROPOSAL_FIELDS} }} }}"
        ))
        .await
        {
            Ok(d) => Ok(Some(
                kept::worded_now(|| read_proposal(&d["proposal"])).await??,
            )),
            // (None: it is not open, or not shown to whoever asks, by the
            // service's own word.)
            Err(failed) => {
                let standing = ask(format!("query {{ proposalStanding(id: {id}) }}"))
                    .await
                    .map(|d| standing_said(&d, "proposalStanding"));
                not_answered(failed, standing).map(|_| None)
            }
        }
    }

    async fn history(&self, account: String) -> Result<Vec<Closed>> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ history(account: {}) {{ {CLOSED_FIELDS} }} }}",
            quoted(&account)?
        ))
        .await?;
        Ok(list(&d, "history").map(read_closed).collect())
    }

    async fn waiting_count(&self, person: String, role: String) -> Result<u32> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ waitingCount(person: {}, role: {}) }}",
            quoted(&person)?,
            quoted(&role)?
        ))
        .await?;
        Ok(number(&d, "waitingCount") as u32)
    }

    async fn ready_of(&self, account: String) -> Result<Vec<Proposal>> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ readyOf(account: {}) {{ {PROPOSAL_FIELDS} }} }}",
            quoted(&account)?
        ))
        .await?;
        proposals_worded(&d["readyOf"]).await
    }

    async fn ready_count(&self, person: String, role: String) -> Result<u32> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ readyCount(person: {}, role: {}) }}",
            quoted(&person)?,
            quoted(&role)?
        ))
        .await?;
        Ok(number(&d, "readyCount") as u32)
    }

    async fn send_outcome(&self, account: String, person: String) -> Result<Outcome> {
        own_view_only()?;
        let d = ask(format!(
            "query {{ sendOutcome(account: {}, person: {}) {{ outcome approvalsNeededAfter canApprove }} }}",
            quoted(&account)?,
            quoted(&person)?
        ))
        .await?;
        let o = &d["sendOutcome"];
        Ok(Outcome {
            outcome: text(o, "outcome"),
            approvals_needed_after: number(o, "approvalsNeededAfter") as u32,
            can_approve: names(o, "canApprove"),
        })
    }

    // ---- what accounts are called ----

    async fn names(&self, accounts: Vec<String>) -> Result<Vec<String>> {
        own_view_only()?;
        // (Worded as every answer is: the host is asked once, for all it has not named yet.)
        kept::worded_now(|| accounts.iter().map(|text| named(text)).collect()).await
    }

    // ---- what is read live ----

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Not followed any more: asked for again, and its answer is the read.)
        picture::start();
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query)).await
    }

    // ---- commands ----

    async fn approve(&self, id: u64) -> Result<bool> {
        own_view_only()?;
        signed_in()?;
        // It shows at once, as not yet confirmed; the chain's word (the
        // service's event, the transaction's outcome) replaces that.
        let change = picture::begin_approve(id);
        match one(method!("approve"), psio::to_pssz(&(id,))).await {
            Ok(applied) => picture::confirm(
                change,
                id,
                kept::me(),
                applied.block.map(|block| block.number),
            ),
            Err(e) => {
                picture::drop_pending(change);
                return Err(e);
            }
        }
        // Whether it is complete now is the chain's to say, after the fact.
        Ok(match self.proposal(id).await? {
            Some(proposal) => proposal.complete,
            None => false,
        })
    }

    async fn reject(&self, id: u64, reason: String) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        one(method!("reject"), psio::to_pssz(&(id, reason))).await?;
        Ok(())
    }

    async fn withdraw(&self, id: u64) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        one(method!("withdraw"), psio::to_pssz(&(id,))).await?;
        Ok(())
    }

    async fn propose_set_record(
        &self,
        account: String,
        members: Vec<Member>,
        needed: u8,
        control: u8,
        public: bool,
        lifetime: u32,
        reason: String,
    ) -> Result<u64> {
        own_view_only()?;
        let person = signed_in()?;
        // A NEW KEY (handed in with no checker) is given the hash of the
        // code its type's checker account holds now. The node's list is
        // asked only where there is one; a key that came with its checker
        // is taken as it was read.
        let mut members = members;
        if members.iter().any(is_new_key) {
            settle_new_keys(&mut members, &current_checkers().await?)?;
        }
        let change = Act {
            sender: account.clone(),
            service: api::SERVICE.to_string(),
            method: "setRecord".to_string(),
            data: set_record_args(&account, &members, needed, control, public, lifetime)?,
        };
        one(
            method!("propose"),
            propose_args(&account, std::slice::from_ref(&change), &reason, None)?,
        )
        .await?;
        // The proposal's number: the newest of this person's that holds exactly this change.
        let mine = self.proposed_by(person).await?;
        mine.iter()
            .filter(|p| {
                same_account(&p.account, &account)
                    && p.actions.len() == 1
                    && p.actions[0].data == change.data
            })
            .map(|p| p.id)
            .max()
            .ok_or_else(|| Error::new("the change was sent, but its proposal is not listed"))
    }

    async fn propose_invite_members(
        &self,
        account: String,
        invites: Vec<Invite>,
        reason: String,
    ) -> Result<u64> {
        own_view_only()?;
        let person = signed_in()?;
        let change = Act {
            sender: account.clone(),
            service: api::SERVICE.to_string(),
            method: "inviteMembers".to_string(),
            data: invite_members_args(&account, &invites)?,
        };
        one(
            method!("propose"),
            propose_args(&account, std::slice::from_ref(&change), &reason, None)?,
        )
        .await?;
        // The proposal's number: the newest of this person's that holds exactly this change.
        let mine = self.proposed_by(person).await?;
        mine.iter()
            .filter(|p| {
                same_account(&p.account, &account)
                    && p.actions.len() == 1
                    && p.actions[0].data == change.data
            })
            .map(|p| p.id)
            .max()
            .ok_or_else(|| Error::new("the change was sent, but its proposal is not listed"))
    }

    async fn name_rule(&self) -> Result<NameRule> {
        own_view_only()?;
        Ok(name_rule())
    }

    async fn create(
        &self,
        name: String,
        needed: u8,
        control: u8,
        invited: Vec<Invite>,
    ) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        let data = new_account_args(&user, &name, needed, control, &invited)?;
        // It shows at once, as being made; the chain's word replaces that.
        let change = picture::begin_making(&name);
        match one(method!("newAccount"), data).await {
            Ok(applied) => {
                picture::confirm_making(change, kept::me());
                // The page reads the id as text: its 32 bytes in hex, and
                // no text where the host was told no id.
                Ok(applied.id.map(|id| hex(&id)).unwrap_or_default())
            }
            Err(e) => {
                picture::drop_pending(change);
                // The chain's own refusal of a name that exists, said to a person.
                if e.text().contains("account already exists") {
                    return Err(Error::of(
                        e.kind(),
                        format!("The name {name} is already taken. Choose another."),
                    ));
                }
                Err(e)
            }
        }
    }

    async fn accept_invite(&self, account: String) -> Result<()> {
        own_view_only()?;
        answer_invite(&account, true).await
    }

    async fn decline_invite(&self, account: String) -> Result<()> {
        own_view_only()?;
        answer_invite(&account, false).await
    }

    // ---- the auth plugin contract ----

    async fn wrap(&self, account: String, parent: String, actions: Vec<Act>) -> Result<Wrapped> {
        host_only()?;
        let person = signed_in()?;
        let proposer = if parent.is_empty() { person } else { parent };
        if actions.is_empty() {
            return Ok(refused("There is nothing to send."));
        }
        // (By number: the account and an action's sender may each be said by name or as the text of a number.)
        if let Some(other) = actions.iter().find(|a| !same_account(&a.sender, &account)) {
            return Ok(refused(format!(
                "Every action must be sent by {account}; one is sent by {}.",
                other.sender
            )));
        }
        let id = wrap_id(&account, &proposer, &actions);
        // Said already: the answer, once.
        if let Some(said) = WAITING.with(|w| {
            let mut w = w.borrow_mut();
            match w.get(&id).map(|waiting| waiting.said.is_some()) {
                Some(true) => w.remove(&id),
                _ => None,
            }
        }) {
            return match said.said.flatten() {
                Some((reason, lifetime)) => wrapped(&said.ask, &reason, lifetime),
                None => Ok(refused("You chose not to send it.")),
            };
        }
        // The proposer's level, and the record's numbers, as the service says them to this person.
        let level = match may_act_of(&account, &proposer).await {
            Ok(level) => level,
            Err(e) => return Ok(refused(format!("{account}: {}", e.text()))),
        };
        if let Some(reason) = level_refusal(&level, &account) {
            return Ok(refused(reason));
        }
        // The record's numbers, for the person to read. Where the record
        // COULD NOT BE READ (not: is not shown to this person), the send
        // still goes by proposal, and the words of the failed read go with
        // it: to the page (`WrapAsk::unread`), which then shows no number
        // as if it were the rule, and to the host (`Wrapped::reason`). So
        // do the words for a record the service has none of, and for one
        // that WAS ANSWERED and cannot be read: each in a sentence of its
        // own.
        let (record, unread) = match record_asked(&account).await {
            Ok(Ok(answered)) => match read_record(&answered) {
                Ok(record) => (Some(record), String::new()),
                Err(e) => (None, record_broken(&account, e.text())),
            },
            Ok(Err(NotAnswered::NotMember)) => (None, String::new()),
            Ok(Err(NotAnswered::NoRecord)) => (None, no_record(&account)),
            Err(e) => (None, record_unread(&account, e.text())),
        };
        // What each action says, its accounts by name: asked of the host for all of them together.
        let headlines = kept::worded_now(|| {
            actions
                .iter()
                .map(|a| {
                    if a.service == api::SERVICE {
                        headline(a)
                    } else {
                        format!("{} · {}", named(&a.service), a.method)
                    }
                })
                .collect::<Vec<String>>()
        })
        .await?;
        let ask = WrapAsk {
            id: id.clone(),
            account: account.clone(),
            proposer,
            headlines,
            actions,
            approvals_needed: record.as_ref().map_or(0, |r| r.approvals_needed),
            approvers: record.as_ref().map_or(0, |r| r.approvers),
            level,
            lifetime: record.as_ref().map_or(0, |r| r.lifetime),
            unread,
        };
        WAITING.with(|w| {
            w.borrow_mut()
                .entry(id.clone())
                .or_insert(Waiting { ask, said: None });
        });
        // The person says why, and for how long, on this service's own page.
        let service = host::service();
        let _ = host::present("request", id.clone()).await;
        Err(Error::needs_user(
            &service,
            &id,
            format!("{account} sends by proposal: say why, in its own window"),
        ))
    }

    async fn render(&self, action: Act) -> Result<Rendered> {
        host_only()?;
        if action.service != api::SERVICE {
            return Err(Error::new("not an action of the shared-account service"));
        }
        // The line and the address name accounts: by name, asked of the host for both together.
        kept::worded_now(|| {
            let detail = match method_name(&action.method).as_str() {
                "propose" => psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(
                    &action.data,
                )
                .map(|(role, ..)| address_of(role.value, "waiting"))
                .unwrap_or_else(|_| "/".to_string()),
                "approve" | "withdraw" | "sendPreApproved" => {
                    psio::from_pssz::<(u64,)>(&action.data)
                        .map(|(id,)| format!("/#/proposal/{id}"))
                        .unwrap_or_else(|_| "/".to_string())
                }
                _ => "/".to_string(),
            };
            Rendered {
                headline: headline(&action),
                detail,
            }
        })
        .await
    }

    async fn working_on(&self, account: String, action: Act) -> Result<Working> {
        host_only()?;
        let d = ask(format!(
            "query {{ working(account: {}, hash: \"{}\") {{ state line proposals {{ proposal state }} }} }}",
            quoted(&account)?,
            action_hash(&action)?
        ))
        .await?;
        let w = &d["working"];
        let open = list(w, "proposals")
            .filter(|p| text(p, "state") == "deciding")
            .map(|p| number(p, "proposal"))
            .max();
        // (The account as the host handed it, a name or the text of a number: by number, and the address by name.)
        let on = self::account(&account)?.value;
        let link = kept::worded_now(|| {
            let waiting = address_of(on, "waiting");
            match open {
                Some(id) if !waiting.is_empty() => format!("{waiting}/{id}"),
                _ => waiting,
            }
        })
        .await?;
        Ok(Working {
            state: text(w, "state"),
            headline: text(w, "line"),
            link,
        })
    }

    async fn page(&self, account: String) -> Result<String> {
        host_only()?;
        let of = self::account(&account)?.value;
        kept::worded_now(|| address_of(of, "people")).await
    }

    async fn level(&self, account: String, person: String) -> Result<String> {
        host_only()?;
        may_act_of(&account, &person).await
    }

    // ---- the approval page's ----

    async fn pending_wrap(&self, id: String) -> Result<Option<WrapAsk>> {
        own_view_only()?;
        Ok(WAITING.with(|w| {
            w.borrow()
                .get(&id)
                .filter(|waiting| waiting.said.is_none())
                .map(|waiting| waiting.ask.clone())
        }))
    }

    async fn answer_wrap(
        &self,
        id: String,
        send: bool,
        reason: String,
        lifetime: u32,
    ) -> Result<()> {
        // The person's word, given on this service's own page: no other app can give it.
        own_view_only()?;
        if reason.len() > 512 {
            return Err(Error::new("the reason is too long"));
        }
        if send && lifetime != 0 && !(60..=30 * 24 * 60 * 60).contains(&lifetime) {
            return Err(Error::new("a proposal stays open from a minute to 30 days"));
        }
        let known = WAITING.with(|w| {
            let mut w = w.borrow_mut();
            match w.get_mut(&id) {
                Some(waiting) if waiting.said.is_none() => {
                    waiting.said = Some(send.then_some((reason, lifetime)));
                    true
                }
                _ => false,
            }
        });
        if !known {
            return Err(Error::new("that send is not waiting any more"));
        }
        // Decided: the client goes back, and the send is asked of this plugin once more.
        host::dismiss(id).await
    }

    // ---- the terminal view's ----

    async fn shared(&self) -> Result<Vec<Shared>> {
        own_view_only()?;
        let user = signed_in()?;
        let registry = roles_client_api::api::Proxy(psibase_client_plugin::Remote::to(
            roles_client_api::SERVICE.to_string(),
        ));
        Ok(shared_of(registry.roles_of(user).await?))
    }
}

/// The rows of the registry that are shared accounts: this service's.
pub fn shared_of(rows: Vec<roles_client_api::Role>) -> Vec<Shared> {
    rows.into_iter()
        .filter(|row| row.auth_service == api::SERVICE)
        .map(|row| Shared {
            account: row.account,
            level: row.level,
            via: row.via,
            waiting: row.waiting,
            ready: row.ready,
        })
        .collect()
}

/// One answer of a live query: the query run over what is held, after
/// what is held was read if it was not.
///
/// THE ACCOUNTS OF THE ANSWER ARE NAMED TOGETHER (`kept::worded_now`): the
/// answer is made, and where it had to write an account whose number does
/// not give its name back and whose spelling is not known yet, the host is
/// asked for all of those in one call and the answer is made again. The
/// node is not asked, and what is held is not changed by it.
async fn evaluate(query: &[u8]) -> Result<Live> {
    let user = host::user();
    if !user.is_empty() {
        picture::ensure().await?;
    }
    let (answer, pending) = kept::worded_now(|| {
        let root = query::Root::new(user.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        (answer, root.pending.get())
    })
    .await?;
    Ok(Live {
        block: picture::as_of(),
        pending,
        // (False: the answer is as of when it was read, and is read again
        // only when a query is opened.)
        followed: picture::followed(),
        answer,
    })
}

psibase_client_plugin::export! {
    contract: 4,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&AuthMulti, &m.method, &m.body).await },
}
