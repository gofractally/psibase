//! What the plugin decides and packs, with no host in it: the tests ask
//! these directly (`tests/logic.rs` includes this file).

use psibase::{AccountNumber, Action, Claim, MethodNumber};
use serde_json::Value;

/// One action: who sends it, the service, the method, the packed arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub sender: String,
    pub service: String,
    pub method: String,
    pub data: Vec<u8>,
}

/// `auth-multi`'s member as the action `setRecord` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedMember {
    pub account: Option<AccountNumber>,
    pub key: Option<Claim>,
    pub level: u8,
    pub label: String,
}

/// A member as a page names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMember {
    pub account: Option<String>,
    /// The verify service and the key as that service reads it.
    pub key: Option<(String, Vec<u8>)>,
    pub level: String,
    pub label: String,
}

pub const SERVICE_NAME: &str = "auth-multi";

/// The send of proposal `id`, with its packed arguments: the one action of the account's own unsigned
/// transaction, and the one action of the transaction a member sends as themselves where the account
/// cannot pay (the service takes a member's send only alone).
pub fn send_of(id: u64) -> (&'static str, Vec<u8>) {
    ("sendPreApproved", psio::to_pssz(&(id,)))
}

/// The code of the host's error for a `push-pre-approved` THE NODE refused, and the kind its message
/// begins with (packages/user/Supervisor/ui/src/plugin/roles-host.ts, `REFUSED.node`): after the kind come
/// the node's own words, cut at 300 characters.
pub const NODE_REFUSED_CODE: u32 = 8;
pub const NODE_REFUSED: &str = "node-refused: ";
/// What the network's resource service says, after an account, of an account that cannot pay for a
/// transaction it is billed for
/// (packages/system/VirtualServer/service/src/tx_cache/balance_cache.rs). It says the account as the
/// text of its number: the name, or `#` and 13 characters for a name that does not fit its number.
pub const NO_FUEL_WORDS: &str = " has insufficient resource balance";
/// The kind this plugin's own error begins with where the account's send was refused because the
/// account has no fuel (`ErrorType::OutOfFuel`): THE MARK the service's pages go by.
pub const OUT_OF_FUEL: &str = "out-of-fuel: ";

/// WHETHER THE ACCOUNT'S OWN SEND WAS REFUSED BECAUSE `account`, WHICH IS BILLED FOR IT, HAS NO FUEL:
/// `code` and `message` are the host's error for the `push-pre-approved` of `account`'s send.
///
/// THIS IS THE ONE PLACE THAT READS THE WORDS. Neither the node's refusal nor the host's error has a
/// mark of its own for "the account that pays has no fuel" (the node says who refused, a service or
/// itself, and which action; the host says that the node refused, code 8). So it is told by the
/// resource service's sentence, and only when the refusal is EXACTLY that sentence about EXACTLY the
/// account whose send was pushed (as the resource service says an account: the text of its number):
/// the same words about another account, the words inside a longer text, a text that was cut off,
/// and every other refusal are not it. Everything after this goes by the mark this plugin then gives
/// (`OUT_OF_FUEL`), never by text.
pub fn refused_for_fuel(account: AccountNumber, code: u32, message: &str) -> bool {
    let billed = account.to_string();
    code == NODE_REFUSED_CODE
        && account.value != 0
        && message
            .strip_prefix(NODE_REFUSED)
            .and_then(|words| words.strip_prefix(billed.as_str()))
            == Some(NO_FUEL_WORDS)
}

/// The message of this plugin's own error for that (`ErrorType::OutOfFuel`): the kind, which is the
/// mark, then words that can be read as they are (the pages say it in their own). `account`: its
/// name, as the page gave it.
pub fn out_of_fuel(account: &str) -> String {
    format!("{OUT_OF_FUEL}{account} is out of fuel")
}

pub fn account_number(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|number| number.value != 0)
}

pub enum Said {
    /// The service said no, in its own words.
    Refusal(String),
    Garbled(String),
}

/// The `data` of an answer; an answer with errors is a refusal.
pub fn answer_data(json: &str) -> Result<Value, Said> {
    let mut value: Value =
        serde_json::from_str(json).map_err(|_| Said::Garbled("not an answer".to_string()))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Said::Refusal(
            error["message"]
                .as_str()
                .unwrap_or("the shared-account service refused")
                .to_string(),
        ));
    }
    if !value["data"].is_object() {
        return Err(Said::Garbled("no data".to_string()));
    }
    Ok(value["data"].take())
}

/// Why these actions cannot be what `account` sends; none: they can.
pub fn unsendable(account: &str, actions: &[Act]) -> Option<String> {
    if actions.is_empty() {
        return Some("There is nothing to send.".to_string());
    }
    if actions.len() > 16 {
        return Some(format!(
            "A proposal holds at most 16 actions; this is {}.",
            actions.len()
        ));
    }
    // (By number: the account and an action's sender may each be said by name or as the text of the number,
    // which for an account with a hashed name are two texts. gofractally/psibase#2718 item 8.)
    let own = account_number(account);
    if let Some(other) = actions
        .iter()
        .find(|a| own.is_none() || account_number(&a.sender) != own)
    {
        return Some(format!(
            "Every action must be sent by {account}; one is sent by {}.",
            other.sender
        ));
    }
    if actions
        .iter()
        .any(|a| account_number(&a.service).is_none() || account_number(&a.sender).is_none())
    {
        return Some("An action names something that is not an account.".to_string());
    }
    None
}

/// What a level means for a send: a refusal's words, or nothing.
pub fn level_refusal(level: &str, account: &str) -> Option<String> {
    match level {
        "propose" | "approve" => None,
        "view" => Some(format!("You can view {account} but not act for it.")),
        _ => Some(format!("You are not one of the people of {account}.")),
    }
}

fn chain_action(act: &Act) -> Option<Action> {
    Some(Action {
        sender: account_number(&act.sender)?,
        service: account_number(&act.service)?,
        method: MethodNumber::from(act.method.as_str()),
        rawData: act.data.clone().into(),
    })
}

/// The arguments of `propose(account, actions, reason, lifetime)`.
pub fn propose_args(
    account: &str,
    actions: &[Act],
    reason: &str,
    lifetime: Option<u32>,
) -> Result<Vec<u8>, String> {
    let role = account_number(account).ok_or_else(|| format!("{account:?} is not an account"))?;
    let list: Vec<Action> = actions
        .iter()
        .map(chain_action)
        .collect::<Option<_>>()
        .ok_or_else(|| "An action names something that is not an account.".to_string())?;
    Ok(psio::to_pssz(&(role, list, reason.to_string(), lifetime)))
}

/// What the person said on the ask page, as the page hands it back to
/// `wrap`: packed (pssz), by this plugin (`pack_said`) and read by it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct SaidOnPage {
    pub reason: String,
    /// Seconds the proposal stays open; 0: the record's setting.
    pub lifetime: u32,
}

fn checked_said(reason: &str, lifetime: u32) -> Result<(String, Option<u32>), String> {
    let reason = reason.trim().to_string();
    if reason.len() > 512 {
        return Err("The reason is too long (at most 512 bytes).".to_string());
    }
    match lifetime {
        0 => Ok((reason, None)),
        seconds if (60..=30 * 24 * 60 * 60).contains(&seconds) => Ok((reason, Some(seconds))),
        _ => Err("A proposal stays open from a minute to 30 days.".to_string()),
    }
}

/// The bytes the ask page hands back for this reason and lifetime.
pub fn pack_said(reason: &str, lifetime: u32) -> Result<Vec<u8>, String> {
    let (reason, lifetime) = checked_said(reason, lifetime)?;
    Ok(psio::to_pssz(&SaidOnPage {
        reason,
        lifetime: lifetime.unwrap_or(0),
    }))
}

pub fn read_said(said: &[u8]) -> Result<(String, Option<u32>), String> {
    let said = psio::from_pssz::<SaidOnPage>(said)
        .map_err(|_| "The page's answer could not be read.".to_string())?;
    checked_said(&said.reason, said.lifetime)
}

/// What `parent` sends instead of `actions`: one `propose`. (An Approve
/// member's proposal carries its approval.)
pub fn proposal_for(
    account: &str,
    parent: &str,
    actions: &[Act],
    said: &[u8],
) -> Result<Act, String> {
    let (reason, lifetime) = read_said(said)?;
    Ok(Act {
        sender: parent.to_string(),
        service: SERVICE_NAME.to_string(),
        method: "propose".to_string(),
        data: propose_args(account, actions, &reason, lifetime)?,
    })
}

pub fn level_number(word: &str) -> Option<u8> {
    match word {
        "view" => Some(1),
        "propose" => Some(2),
        "approve" => Some(3),
        _ => None,
    }
}

/// The arguments of the `propose` that holds one `setRecord` of `account`.
pub fn set_record_proposal(
    account: &str,
    members: &[NewMember],
    needed: u8,
    control: u8,
    public: bool,
    lifetime: u32,
    reason: &str,
) -> Result<Vec<u8>, String> {
    let role = account_number(account).ok_or_else(|| format!("{account:?} is not an account"))?;
    let mut packed = Vec::new();
    for member in members {
        let level = level_number(&member.level)
            .ok_or_else(|| format!("{:?} is not a level", member.level))?;
        packed.push(match (&member.account, &member.key) {
            (Some(name), None) => PackedMember {
                account: Some(
                    account_number(name).ok_or_else(|| format!("{name:?} is not an account"))?,
                ),
                key: None,
                level,
                label: member.label.clone(),
            },
            (None, Some((service, key))) => PackedMember {
                account: None,
                key: Some(Claim {
                    service: account_number(service)
                        .ok_or_else(|| format!("{service:?} is not an account"))?,
                    rawData: key.clone().into(),
                }),
                level,
                label: member.label.clone(),
            },
            _ => return Err("A member is a key or an account, one of the two.".to_string()),
        });
    }
    let change = Act {
        sender: account.to_string(),
        service: SERVICE_NAME.to_string(),
        method: "setRecord".to_string(),
        data: psio::to_pssz(&(role, packed, needed, control, public, lifetime)),
    };
    propose_args(account, &[change], reason, None)
}

/// One person an account invites, as `inviteMembers` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedInvite {
    pub person: AccountNumber,
    pub level: u8,
    pub label: String,
}

/// One person a new account invites, as `newAccount` takes it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct PackedInvited {
    pub person: AccountNumber,
    pub level: u8,
}

/// The arguments of the `propose` that holds one `inviteMembers` of
/// `account`: `invites` are (account, level). Somebody, nobody twice, not
/// the account itself.
pub fn invite_members_proposal(
    account: &str,
    invites: &[(String, String)],
    reason: &str,
) -> Result<Vec<u8>, String> {
    let role = account_number(account).ok_or_else(|| format!("{account:?} is not an account"))?;
    if invites.is_empty() {
        return Err("Nobody is invited.".to_string());
    }
    let mut packed: Vec<PackedInvite> = Vec::new();
    for (name, level) in invites {
        let person = account_number(name).ok_or_else(|| format!("{name:?} is not an account"))?;
        if person == role || packed.iter().any(|p| p.person == person) {
            return Err(format!("{name} is named twice."));
        }
        packed.push(PackedInvite {
            person,
            level: level_number(level).ok_or_else(|| format!("{level:?} is not a level"))?,
            label: String::new(),
        });
    }
    let change = Act {
        sender: account.to_string(),
        service: SERVICE_NAME.to_string(),
        method: "inviteMembers".to_string(),
        data: psio::to_pssz(&(role, packed)),
    };
    propose_args(account, &[change], reason, None)
}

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

/// Whether one of these actions changes who controls the account (the
/// service's own rule: `is_control`).
pub fn is_control(actions: &[Act]) -> bool {
    actions.iter().any(|a| {
        (a.service == SERVICE_NAME
            && ["setRecord", "setDefiner", "inviteMembers"]
                .contains(&method_name(&a.method).as_str()))
            || (a.service == "accounts" && method_name(&a.method) == "setAuthServ")
            || (a.service == "transact" && method_name(&a.method) == "runAs")
            // (Who owns an account under auth-delg: sent as an account this
            // one owns, it is put to this account. By the method's number,
            // as the service compares it: an app names it `setOwner`, the
            // chain keeps it in small letters.)
            || (a.service == "auth-delg"
                && MethodNumber::from(a.method.as_str()) == MethodNumber::from("setOwner"))
    })
}

/// How many approvals these actions need by the record as the query gave it.
pub fn needed_for(record: &Value, actions: &[Act]) -> u8 {
    let field = if is_control(actions) {
        "controlNeeded"
    } else {
        "approvalsNeeded"
    };
    record[field].as_u64().unwrap_or(0).min(255) as u8
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect(),
    )
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The members of a record that are keys: (verify service, key).
pub fn key_members(record: &Value) -> Vec<(String, Vec<u8>)> {
    record["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["level"] == "approve")
        .filter_map(|m| {
            Some((
                m["keyService"].as_str()?.to_string(),
                unhex(m["key"].as_str()?)?,
            ))
        })
        .filter(|(service, key)| !service.is_empty() && !key.is_empty())
        .collect()
}

// ---------------------------------------------------------------------------
// THE ROAD OF A SEND (gofractally/psibase#3031). The owner's rule: a direct
// send when one person's signatures are enough; a staged proposal only when
// several must approve.
//
// Where the next account toward the person is a member whose ONE approval
// the record takes for these actions, the account itself sends them as they
// are, signed with that member's own sign-in key: no page, no reason, no
// stored proposal. The service accepts it (`checkAuthSys`: an approving
// account member is satisfied by a claim its own auth service accepts).
// Everywhere else the road is the proposal's, as before.

/// The auth service of an account that signs in with one key of its own. A
/// member under it is the one kind whose own key this plugin can name: that
/// service keeps the member's key record in the open, and its plugin makes
/// the proof.
pub const SIGN_IN_SERVICE: &str = "auth-sig";
/// Where that service's plugin is asked for a proof: the plugin and the
/// interface every auth service's plugin has for the transaction's plugin.
pub const AUTH_PLUGIN: &str = "plugin";
pub const USER_AUTH_HOOK: &str = "transact-hook-user-auth";
/// The plugin that puts a transaction together: it alone is answered a claim
/// or a proof.
pub const TRANSACT: &str = "transact";

/// A key as a claim names it: the verify service, and the key as that
/// service reads it.
pub type Key = (String, Vec<u8>);

/// What `record(account)` is asked for where the road is decided.
pub const RECORD_ROAD_FIELDS: &str =
    "members { account keyService key level } approvalsNeeded controlNeeded membersHidden";

/// What the decisions below read outside themselves, so that a test can play
/// the host.
pub trait Reads {
    /// The record of `account` (`RECORD_ROAD_FIELDS`) as the service answers
    /// whoever is signed in. None: it was not answered.
    fn record(&mut self, account: &str) -> Option<Value>;
    /// How many of these keys the device's vault holds.
    fn vault_holds(&mut self, keys: &[Key]) -> u8;
    /// The auth service of `account` as the chain says it now. None: there is
    /// no such account, or it was not answered.
    fn auth_service(&mut self, account: &str) -> Option<String>;
    /// The sign-in key of `account`, an account under `SIGN_IN_SERVICE`, as
    /// that service gives it for a claim. None: it has none, or it was not
    /// answered.
    fn sign_in_key(&mut self, account: &str) -> Option<Key>;
    /// The level the service says of `person` in `account` (`mayAct`). None:
    /// it does not say it to whoever asks.
    fn level(&mut self, account: &str, person: &str) -> Option<String>;
    /// The account signed in here, as the host says it to this plugin.
    fn signed_in(&mut self) -> Option<String>;
}

/// Whether `member` ALONE satisfies `record` for `actions`: these actions
/// need ONE approval by the record's own number for them (the control number
/// where one of them changes who controls the account), and `member` is one
/// of its approving account members. With no action: for an action that
/// changes nothing of control.
pub fn approves_alone(record: &Value, member: &str, actions: &[Act]) -> bool {
    // (By number, as everywhere: an account may be said by name or as the
    // text of its number.)
    let Some(member) = account_number(member) else {
        return false;
    };
    needed_for(record, actions) == 1
        && record["members"].as_array().into_iter().flatten().any(|m| {
            m["level"] == "approve"
                && m["account"].as_str().and_then(account_number) == Some(member)
        })
}

/// What `wrap` answers before the person said anything on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Road {
    /// THE ACCOUNT ITSELF SENDS the actions as they are, signed with `needed`
    /// of `keys`.
    Keys { keys: Vec<Key>, needed: u8 },
    /// Nothing is sent: why.
    Refused(String),
    /// BY PROPOSAL: the person is asked on the service's own page first.
    Ask,
    /// The next account toward the person is no account's name: nothing was
    /// read with it.
    NoSuchName,
}

/// THE ROAD of what `account` is to send, `parent` being the next account
/// toward the person (none: there is nobody further).
pub fn road<R: Reads>(reads: &mut R, account: &str, parent: Option<&str>, actions: &[Act]) -> Road {
    let record = reads.record(account);
    // The account's own keys, where this device holds enough of them: then
    // it ends here and nothing is proposed.
    if let Some(record) = &record {
        let keys = key_members(record);
        let needed = needed_for(record, actions);
        if needed > 0 && keys.len() >= needed as usize && reads.vault_holds(&keys) >= needed {
            return Road::Keys { keys, needed };
        }
    }
    let Some(parent) = parent else {
        return Road::Refused(format!(
            "{account} sends by proposal, and nobody is there to propose it."
        ));
    };
    if account_number(parent).is_none() {
        return Road::NoSuchName;
    }
    // ONE PERSON'S SIGNATURE IS ENOUGH: the member's own sign-in key, needed
    // once. Only for a member that signs in with one key of its own; any
    // other goes by proposal, as before.
    if let Some(record) = &record {
        if approves_alone(record, parent, actions)
            && reads.auth_service(parent).as_deref() == Some(SIGN_IN_SERVICE)
        {
            if let Some(key) = reads.sign_in_key(parent) {
                return Road::Keys {
                    keys: vec![key],
                    needed: 1,
                };
            }
        }
    }
    // BY PROPOSAL, which the next account toward the person makes. The
    // proposer's level, where the service tells it to this person (it tells
    // a person about itself and a member about anybody). Where it does not,
    // the chain has the last word when the proposal arrives.
    if let Some(level) = reads.level(account, parent) {
        if let Some(reason) = level_refusal(&level, account) {
            return Road::Refused(reason);
        }
    }
    Road::Ask
}

// THE CLAIM AND THE PROOF OF A SEND AS THE ACCOUNT. The transaction's own
// plugin asks the SENDER's auth plugin for them; for a shared account that
// is this plugin, which has no key. No action is in sight there (a name, and
// for the proof a hash): which actions go this road was decided in `road`,
// and the chain holds each action to the record's number for it.

/// Why a claim or a proof is not given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The caller is not the transaction's own plugin: nothing was read.
    NotTransact,
    /// Nobody signs for the account: why, in words.
    Nobody(String),
}

/// WHO SIGNS A SEND AS `account`: THE ACCOUNT SIGNED IN HERE, and only where
/// the record takes its one approval for a send and it signs in with one key
/// of its own. Asked by anybody but the transaction's own plugin (`caller`:
/// the host's own stamp of who calls): refused, and nothing is read.
fn who_signs<R: Reads>(reads: &mut R, caller: &str, account: &str) -> Result<String, Refusal> {
    if caller != TRANSACT {
        return Err(Refusal::NotTransact);
    }
    let nobody = |why: String| Err(Refusal::Nobody(why));
    // (Nothing is asked with a name that is no account's.)
    if account_number(account).is_none() {
        return nobody(format!("{account:?} is not an account."));
    }
    let Some(member) = reads
        .signed_in()
        .filter(|name| account_number(name).is_some())
    else {
        return nobody(format!("Nobody is signed in here to sign for {account}."));
    };
    let alone = reads
        .record(account)
        .is_some_and(|record| approves_alone(&record, &member, &[]));
    if !alone {
        return nobody(format!(
            "{account} is not sent with the one signature of {member}: it sends by proposal."
        ));
    }
    if reads.auth_service(&member).as_deref() != Some(SIGN_IN_SERVICE) {
        return nobody(format!("{member} does not sign in with a key of its own."));
    }
    Ok(member)
}

/// THE CLAIM of a send as `account`: the signer's OWN sign-in key, as its
/// own service gives it, and no other key.
pub fn claim_for<R: Reads>(reads: &mut R, caller: &str, account: &str) -> Result<Key, Refusal> {
    let member = who_signs(reads, caller, account)?;
    reads
        .sign_in_key(&member)
        .ok_or_else(|| Refusal::Nobody(format!("{member} has no sign-in key.")))
}

/// What is asked of the signer's own sign-in service for the proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofAsk {
    pub service: String,
    pub plugin: String,
    pub interface: String,
    /// Under whose name it is asked: the signer's.
    pub account: String,
    pub hash: Vec<u8>,
}

/// THE PROOF of a send as `account` is passed to the plugin of the signer's
/// own sign-in service UNDER THE SIGNER'S NAME, the hash AS IT WAS GIVEN.
/// Refused exactly where the claim is.
pub fn proof_ask<R: Reads>(
    reads: &mut R,
    caller: &str,
    account: &str,
    hash: &[u8],
) -> Result<ProofAsk, Refusal> {
    let member = who_signs(reads, caller, account)?;
    Ok(ProofAsk {
        service: SIGN_IN_SERVICE.to_string(),
        plugin: AUTH_PLUGIN.to_string(),
        interface: USER_AUTH_HOOK.to_string(),
        account: member,
        hash: hash.to_vec(),
    })
}

/// The one ask the hook makes beyond its reads: THE PROOF ITSELF, of the
/// plugin of the signer's own sign-in service.
pub trait Proves: Reads {
    type Error;

    /// The proof `ask` names, with the claim the transaction's plugin handed
    /// back. Only `proof_for` asks it.
    fn prove(
        &mut self,
        ask: &ProofAsk,
        claim: Option<&Key>,
    ) -> Result<Option<Vec<u8>>, Self::Error>;
}

/// Why no proof is answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoProof<E> {
    /// Refused here: NO PROOF WAS ASKED FOR.
    Refused(Refusal),
    /// It was asked for, and the asking failed.
    Failed(E),
}

/// THE PROOF of a send as `account`. THE SIGN-IN SERVICE IS ASKED ONLY AFTER
/// the caller and the signer are settled (`proof_ask`): for a caller that is
/// not the transaction's own plugin, and wherever nobody signs for the
/// account, nothing is asked of it at all, so nothing is signed.
pub fn proof_for<H: Proves>(
    host: &mut H,
    caller: &str,
    account: &str,
    hash: &[u8],
    claim: Option<&Key>,
) -> Result<Option<Vec<u8>>, NoProof<H::Error>> {
    let ask = proof_ask(host, caller, account, hash).map_err(NoProof::Refused)?;
    host.prove(&ask, claim).map_err(NoProof::Failed)
}

/// What `working(account, hash)` is asked with: 64 hex digits of
/// sha256(service ‖ method ‖ arguments), the two names as their numbers,
/// least significant byte first.
pub fn action_hash(act: &Act) -> Option<String> {
    let mut bytes = account_number(&act.service)?.value.to_le_bytes().to_vec();
    bytes.extend_from_slice(&MethodNumber::from(act.method.as_str()).value.to_le_bytes());
    bytes.extend_from_slice(&act.data);
    Some(hex(psibase::sha256(&bytes).as_ref()))
}

/// (state, line, the newest proposal still deciding) of a `working` answer.
pub fn working_of(working: &Value) -> (String, String, Option<u64>) {
    let number = |v: &Value| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|t| t.parse().ok()))
    };
    let open = working["proposals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["state"] == "deciding")
        .filter_map(|p| number(&p["proposal"]))
        .max();
    let line: String = working["line"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(60)
        .collect();
    (
        working["state"].as_str().unwrap_or("none").to_string(),
        line,
        open,
    )
}

fn short(text: String) -> String {
    if text.chars().count() <= 60 {
        text
    } else {
        let cut: String = text.chars().take(59).collect();
        format!("{cut}…")
    }
}

/// THE METHOD OF AN ACTION AS A LINE MAY SAY IT (gofractally/psibase#2718
/// item 8). A METHOD IS A NUMBER: the text of the number is the name in
/// small letters where the name fits the number, and `#` and the digits of
/// a hash where it does not, which is no name. This service's own method
/// is said by its own spelling ([`method_name`]); another's by the text of
/// its number, and where that is no name there is NONE to say: nothing
/// gives a plugin another service's spelling of its method.
pub fn method_said(service: &str, method: &str) -> Option<String> {
    let method = if service == SERVICE_NAME {
        method_name(method)
    } else {
        method.to_string()
    };
    (!method.starts_with('#')).then_some(method)
}

/// The plain "service: method" of an action nothing more is said of; the
/// service alone where the method has no name to say ([`method_said`]).
pub fn plain_title(service: &str, method: &str) -> String {
    match method_said(service, method) {
        Some(method) => format!("{service}: {method}"),
        None => service.to_string(),
    }
}

/// The line of an action a proposal holds, in a headline: its service and
/// its method, under the same rule ([`method_said`]).
pub fn sends_line(action: &Action) -> String {
    let service = action.service.to_string();
    match method_said(&service, &action.method.to_string()) {
        Some(method) => format!("{service} · {method}"),
        None => service,
    }
}

/// What one of this service's own actions says, in at most 60 characters.
pub fn headline(act: &Act) -> String {
    let id = || psio::from_pssz::<(u64,)>(&act.data).ok().map(|(id,)| id);
    short(match method_name(&act.method).as_str() {
        "propose" => {
            match psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&act.data) {
                Ok((role, actions, _, _)) if actions.len() == 1 => {
                    format!("Propose to {role}: {}", sends_line(&actions[0]))
                }
                Ok((role, actions, _, _)) => {
                    format!("Propose to {role}: {} actions", actions.len())
                }
                Err(_) => "Propose something to a shared account".to_string(),
            }
        }
        "approve" => id().map_or("Approve a proposal".to_string(), |id| {
            format!("Approve proposal {id}")
        }),
        "reject" => match psio::from_pssz::<(u64, String)>(&act.data) {
            Ok((id, _)) => format!("Reject proposal {id}"),
            Err(_) => "Reject a proposal".to_string(),
        },
        "withdraw" => id().map_or("Withdraw a proposal".to_string(), |id| {
            format!("Withdraw proposal {id}")
        }),
        "sendPreApproved" => id().map_or("Send an approved proposal".to_string(), |id| {
            format!("Send approved proposal {id}")
        }),
        "setRecord" => {
            match psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(
                &act.data,
            ) {
                // (A record that is public says so in its one line too: where only this line is shown, an
                // approver still reads the word. What it opens is `cautions`.)
                Ok((role, members, needed, _, public, _)) => {
                    let approvers = members.iter().filter(|m| m.level == 3).count();
                    format!(
                        "Change who controls {role}: {needed} of {approvers}, {} listed{}",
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
                    "Make the shared account {name}: {needed} to approve, {} invited",
                    invited.len()
                ),
                Err(_) => "Make a shared account".to_string(),
            }
        }
        "inviteMembers" => match psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data) {
            Ok((role, invites)) => match &invites[..] {
                [one] => format!("Invite {} to {role}", one.person),
                many => format!("Invite {} people to {role}", many.len()),
            },
            Err(_) => "Invite somebody to a shared account".to_string(),
        },
        "acceptInvite" => match psio::from_pssz::<(AccountNumber,)>(&act.data) {
            Ok((role,)) => format!("Join {role}"),
            Err(_) => "Join a shared account".to_string(),
        },
        "declineInvite" => match psio::from_pssz::<(AccountNumber,)>(&act.data) {
            Ok((role,)) => format!("Decline to join {role}"),
            Err(_) => "Decline to join a shared account".to_string(),
        },
        "withdrawInvite" => match psio::from_pssz::<(AccountNumber, AccountNumber)>(&act.data) {
            Ok((role, person)) => format!("Take back the invitation of {person} to {role}"),
            Err(_) => "Take back an invitation".to_string(),
        },
        "refresh" => "Tell the registry who the members are".to_string(),
        other => format!("auth-multi · {other}"),
    })
}

/// WHAT "PUBLIC" OPENS (the owner, 2026-12-14): everything a member with View sees, in every app; there is no
/// lesser public. The same words as the client plugin's `api::PUBLIC_MEANS` (two workspaces, one sentence; a
/// test of each holds its copy to the text).
pub const PUBLIC_MEANS: &str = "Anyone signed in can see everything a member with View sees, in every app: balances, files, messages. It is meant for an audit. Whoever looks pays for their own reading.";

/// What an approver must be told about one action beyond its headline; empty for most. A `setRecord` of this
/// service whose record is public: what public opens, whether the account was public before or not.
pub fn cautions(act: &Act) -> Vec<String> {
    if act.service != SERVICE_NAME || method_name(&act.method) != "setRecord" {
        return Vec::new();
    }
    match psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(&act.data) {
        Ok((role, _, _, _, true, _)) => vec![format!("{role} would be public. {PUBLIC_MEANS}")],
        _ => Vec::new(),
    }
}

/// The address of an account's page on this service's own site. THE
/// PAGE'S ADDRESS TAKES NAMES ONLY: a small letter, then small letters,
/// digits and `-`, 24 at the most (the page's own rule, and the host's for
/// an account in a path; none of these needs escaping). An account whose
/// number does not give its name back is `#...` here (this plugin's world
/// has no call that names an account), and a numbered account is `name+3`:
/// neither is such a name, and neither gets an address that opens nothing.
fn address(role: AccountNumber, tab: &str) -> Option<String> {
    let name = role.to_string();
    let mut letters = name.bytes();
    let takes = name.len() <= 24
        && letters.next().is_some_and(|b| b.is_ascii_lowercase())
        && letters.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    takes.then(|| format!("/#/{name}/{tab}"))
}

/// The page of this service's own site that shows the action in full; none
/// where the account's page cannot be addressed ([`address`]).
pub fn detail(act: &Act) -> Option<String> {
    match method_name(&act.method).as_str() {
        "propose" => {
            psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&act.data)
                .ok()
                .and_then(|(role, ..)| address(role, "waiting"))
        }
        "setRecord" => {
            psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(&act.data)
                .ok()
                .and_then(|(role, ..)| address(role, "people"))
        }
        "inviteMembers" => psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data)
            .ok()
            .and_then(|(role, _)| address(role, "people")),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// WHAT AN ACTION WOULD DO, IN FULL (`describe`): the one decoder the account's page draws.
//
// A member approves on the account's own page, and what that page says is approved is worked out HERE, from the
// action's own data and the record as it is now, in fixed words. Nobody else's words stand for it: a reason and a
// label are carried apart, as theirs (`quoted`, `label`), and are never a title, a name or a value. Of another
// service's action nothing is said but its service and its method: its data is not read and not shown.

/// A level in the pages' word for it.
pub fn level_word(level: u8) -> String {
    match level {
        1 => "View".to_string(),
        2 => "Propose".to_string(),
        3 => "Approve".to_string(),
        other => format!("Not a level ({other})"),
    }
}

/// How long, in whole days, hours, minutes and seconds: nothing is rounded, so two times that differ never read
/// the same.
pub fn duration_words(seconds: u32) -> String {
    let parts = [
        (seconds / 86400, "day"),
        (seconds % 86400 / 3600, "hour"),
        (seconds % 3600 / 60, "minute"),
        (seconds % 60, "second"),
    ];
    let said: Vec<String> = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, one)| format!("{count} {one}{}", if *count == 1 { "" } else { "s" }))
        .collect();
    if said.is_empty() {
        "0 seconds".to_string()
    } else {
        said.join(" ")
    }
}

/// Who a member is: an account, a key (its verify service and the key as that service reads it), or what the
/// service would refuse (both, or neither).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub account: Option<String>,
    pub key: Option<(String, Vec<u8>)>,
}

impl Who {
    /// The name a line gives them. A key has no name: it is told from another by how its bytes end.
    fn name(&self) -> String {
        let key = |bytes: &[u8]| {
            if bytes.is_empty() {
                "Key (empty)".to_string()
            } else {
                format!("Key …{}", hex(&bytes[bytes.len().saturating_sub(4)..]))
            }
        };
        match (&self.account, &self.key) {
            (Some(account), None) => account.clone(),
            (None, Some((_, bytes))) => key(bytes),
            (Some(account), Some((_, bytes))) => format!("{account} with {}", key(bytes)),
            (None, None) => "Neither an account nor a key".to_string(),
        }
    }
}

/// One member: of the record as it is now, or of the record an action holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub who: Who,
    /// 1 view, 2 propose, 3 approve.
    pub level: u8,
    /// Whoever set it wrote it.
    pub label: String,
}

/// The record of `account` as it is now, as the query service answers one of its people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordNow {
    pub account: String,
    pub members: Vec<Person>,
    pub needed: u32,
    pub approvers: u32,
    pub control: u32,
    pub public: bool,
    pub lifetime: u32,
    /// The service that names the members; none: the record's own list.
    pub definer: Option<String>,
}

/// The fields `record_now` reads: what the plugin asks the query service for.
pub const RECORD_NOW_FIELDS: &str = "members { account keyService key level label } membersHidden definedBy approvalsNeeded approvers public controlNeeded lifetime";

/// The record of `account` as the query service gave it (`RECORD_NOW_FIELDS`). None where it is not whole: no
/// answer, the people hidden from whoever asks, a member or a number that cannot be read. Nothing is compared
/// with half a record.
pub fn record_now(account: &str, record: &Value) -> Option<RecordNow> {
    if record["membersHidden"].as_bool() != Some(false) {
        return None;
    }
    let number = |field: &str| record[field].as_u64().and_then(|n| u32::try_from(n).ok());
    let text = |value: &Value| value.as_str().filter(|t| !t.is_empty()).map(str::to_string);
    let members = record["members"]
        .as_array()?
        .iter()
        .map(|member| {
            let key = match (text(&member["keyService"]), member["key"].as_str()) {
                (Some(service), Some(key)) => Some((service, unhex(key)?)),
                (None, None) | (None, Some("")) => None,
                _ => return None,
            };
            let who = Who {
                account: text(&member["account"]),
                key,
            };
            if who.account.is_some() == who.key.is_some() {
                return None;
            }
            Some(Person {
                who,
                level: level_number(member["level"].as_str()?)?,
                label: member["label"].as_str()?.to_string(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(RecordNow {
        account: account.to_string(),
        members,
        needed: number("approvalsNeeded")?,
        approvers: number("approvers")?,
        control: number("controlNeeded")?,
        public: record["public"].as_bool()?,
        lifetime: number("lifetime")?,
        definer: text(&record["definedBy"]),
    })
}

/// How a line stands against the record as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    /// As now, or nothing to compare it with.
    #[default]
    Same,
    Added,
    Removed,
    Changed,
}

impl Change {
    /// The word the page is handed: "", "added", "removed" or "changed".
    pub fn word(self) -> &'static str {
        match self {
            Change::Same => "",
            Change::Added => "added",
            Change::Removed => "removed",
            Change::Changed => "changed",
        }
    }
}

/// One line of what an action would do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// What the line is about: a person's account, a key, a rule.
    pub name: String,
    /// What it would be.
    pub value: String,
    /// What it is now, where that is not the same. None: as now, or what it is now is not known.
    pub now: Option<String>,
    pub change: Change,
    /// A member's label: THEIR words (whoever proposed it wrote it). Empty: none.
    pub label: String,
    /// The label now, where it is not the same (empty there: none now).
    pub label_now: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Section {
    pub title: String,
    pub lines: Vec<Line>,
}

/// What one action would do, for the page that takes the approval.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Described {
    /// False: this decoder cannot say what the action does (another service's, a method it does not know, data
    /// it cannot read). Then the title is the plain "service: method" and there is nothing else.
    pub known: bool,
    pub title: String,
    pub sections: Vec<Section>,
    /// What an approver must be told before approving (`cautions`).
    pub cautions: Vec<String>,
    /// Words somebody wrote that the action carries (a reason). THEIRS: never the title, never a line.
    pub quoted: Option<String>,
    /// False: the action changes a record, and that record as it is now could not be read, so no line says
    /// what differs.
    pub compared: bool,
}

/// What is said of somebody who is not in the record now.
pub const NOT_IN_IT: &str = "Not in it";
/// What is said of somebody the record would no longer hold.
pub const TAKEN_OUT: &str = "Taken out";
/// Who names the members where no service does.
pub const OWN_LIST: &str = "Its own list";

/// The account whose record an action of this service changes, and so is compared with; none: no record is.
pub fn compared_account(act: &Act) -> Option<String> {
    if act.service != SERVICE_NAME {
        return None;
    }
    let role = match method_name(&act.method).as_str() {
        "setRecord" => psio::from_pssz::<SetRecord>(&act.data).ok()?.0,
        "inviteMembers" => {
            psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data)
                .ok()?
                .0
        }
        "setDefiner" => {
            psio::from_pssz::<(AccountNumber, Option<AccountNumber>)>(&act.data)
                .ok()?
                .0
        }
        _ => return None,
    };
    Some(role.to_string())
}

type SetRecord = (AccountNumber, Vec<PackedMember>, u8, u8, bool, u32);

fn person_of(member: &PackedMember) -> Person {
    Person {
        who: Who {
            account: member.account.map(|account| account.to_string()),
            key: member
                .key
                .as_ref()
                .map(|key| (key.service.to_string(), key.rawData.to_vec())),
        },
        level: member.level,
        label: member.label.clone(),
    }
}

/// A line of a figure: what it would be and, where the record now has another, that one.
fn figure(name: &str, value: String, now: Option<String>) -> Line {
    let now = now.filter(|now| *now != value);
    Line {
        name: name.to_string(),
        change: if now.is_some() {
            Change::Changed
        } else {
            Change::Same
        },
        value,
        now,
        ..Line::default()
    }
}

/// One member as they would be, against who is in the record now (none: not known).
fn person_line(person: &Person, now: Option<&[Person]>) -> Line {
    let mut line = Line {
        name: person.who.name(),
        value: level_word(person.level),
        label: person.label.clone(),
        ..Line::default()
    };
    let Some(now) = now else {
        return line;
    };
    match now.iter().find(|other| other.who == person.who) {
        None => {
            line.change = Change::Added;
            line.now = Some(NOT_IN_IT.to_string());
        }
        Some(same) => {
            if same.level != person.level {
                line.now = Some(level_word(same.level));
            }
            if same.label != person.label {
                line.label_now = Some(same.label.clone());
            }
            if line.now.is_some() || line.label_now.is_some() {
                line.change = Change::Changed;
            }
        }
    }
    line
}

fn keys_among(people: &[Person]) -> String {
    match people.iter().filter(|p| p.who.key.is_some()).count() {
        0 => "None".to_string(),
        keys => keys.to_string(),
    }
}

fn yes_no(yes: bool) -> String {
    (if yes { "Yes" } else { "No" }).to_string()
}

fn of(needed: u32, approvers: u32) -> String {
    format!("{needed} of {approvers}")
}

/// A `setRecord` in full: the people as they would be (each one, changed or not), who would no longer be in
/// it, how many are keys, the approvals a send and a change of control would need, whether anyone may look, and
/// how long proposals stay open. Where the record as it is now is known, every line that differs from it says
/// what it is now.
fn set_record_sections(record: &SetRecord, now: Option<&RecordNow>) -> Vec<Section> {
    let (_, members, needed, control, public, lifetime) = record;
    let people: Vec<Person> = members.iter().map(person_of).collect();
    let before = now.map(|record| &record.members[..]);
    let mut lines: Vec<Line> = people
        .iter()
        .map(|person| person_line(person, before))
        .collect();
    for gone in before
        .into_iter()
        .flatten()
        .filter(|old| !people.iter().any(|person| person.who == old.who))
    {
        lines.push(Line {
            name: gone.who.name(),
            value: TAKEN_OUT.to_string(),
            now: Some(level_word(gone.level)),
            change: Change::Removed,
            label: gone.label.clone(),
            label_now: None,
        });
    }
    lines.push(figure("Keys", keys_among(&people), before.map(keys_among)));
    let approvers = people.iter().filter(|p| p.level == 3).count() as u32;
    vec![
        Section {
            title: "People".to_string(),
            lines,
        },
        Section {
            title: "Rules".to_string(),
            lines: vec![
                figure(
                    "To send",
                    of(*needed as u32, approvers),
                    now.map(|r| of(r.needed, r.approvers)),
                ),
                figure(
                    "To change who controls it",
                    of(*control as u32, approvers),
                    now.map(|r| of(r.control, r.approvers)),
                ),
                figure("Public", yes_no(*public), now.map(|r| yes_no(r.public))),
                figure(
                    "Proposals stay open for",
                    duration_words(*lifetime),
                    now.map(|r| duration_words(r.lifetime)),
                ),
            ],
        },
    ]
}

/// The plain line of an action this decoder cannot say anything about: its service and its method, by name
/// (the service alone where the method's number gives no name: `plain_title`).
fn cannot_say(act: &Act) -> Described {
    Described {
        known: false,
        title: plain_title(&act.service, &act.method),
        ..Described::default()
    }
}

/// WHAT ONE ACTION WOULD DO. `now`: the record, as it is now, of the account whose record the action changes
/// (`compared_account`); a record of another account is not compared with.
///
/// An action of this service is described from its own data: a `setRecord` and an `inviteMembers` in full, any
/// other in its one line. An action of ANOTHER service, a method this decoder does not know and data it cannot
/// read are not described at all (`known` is false): no words are made up for them, and their data is not shown.
pub fn describe(act: &Act, now: Option<&RecordNow>) -> Described {
    if act.service != SERVICE_NAME {
        return cannot_say(act);
    }
    let now = now.filter(|record| Some(&record.account) == compared_account(act).as_ref());
    let known = |sections: Vec<Section>, quoted: Option<String>, compared: bool| Described {
        known: true,
        title: headline(act),
        sections,
        cautions: cautions(act),
        quoted: quoted.filter(|words| !words.trim().is_empty()),
        compared,
    };
    let line = || known(Vec::new(), None, true);
    match method_name(&act.method).as_str() {
        "setRecord" => match psio::from_pssz::<SetRecord>(&act.data) {
            Ok(record) => known(set_record_sections(&record, now), None, now.is_some()),
            Err(_) => cannot_say(act),
        },
        "inviteMembers" => {
            match psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data) {
                Ok((_, invites)) => {
                    let before = now.map(|record| &record.members[..]);
                    let lines = invites
                        .iter()
                        .map(|invite| {
                            let person = Person {
                                who: Who {
                                    account: Some(invite.person.to_string()),
                                    key: None,
                                },
                                level: invite.level,
                                label: invite.label.clone(),
                            };
                            // The label is the one the invited person would carry: an invitation takes
                            // no label from anybody, so none is set against it.
                            let mut line = person_line(&person, before);
                            line.label_now = None;
                            if line.now.is_none() {
                                line.change = Change::Same;
                            }
                            line
                        })
                        .collect();
                    known(
                        vec![Section {
                            title: "Invited".to_string(),
                            lines,
                        }],
                        None,
                        now.is_some(),
                    )
                }
                Err(_) => cannot_say(act),
            }
        }
        "setDefiner" => {
            match psio::from_pssz::<(AccountNumber, Option<AccountNumber>)>(&act.data) {
                Ok((_, definer)) => {
                    let named = |definer: Option<String>| definer.unwrap_or(OWN_LIST.to_string());
                    known(
                        vec![Section {
                            title: "People".to_string(),
                            lines: vec![figure(
                                "Named by",
                                named(definer.map(|d| d.to_string())),
                                now.map(|record| named(record.definer.clone())),
                            )],
                        }],
                        None,
                        now.is_some(),
                    )
                }
                Err(_) => cannot_say(act),
            }
        }
        "propose" => {
            match psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&act.data) {
                Ok((_, actions, reason, lifetime)) => {
                    let mut lines: Vec<Line> = actions
                        .iter()
                        .map(|inner| Line {
                            name: plain_title(
                                &inner.service.to_string(),
                                &inner.method.to_string(),
                            ),
                            ..Line::default()
                        })
                        .collect();
                    if let Some(seconds) = lifetime {
                        lines.push(figure("Stays open for", duration_words(seconds), None));
                    }
                    known(
                        vec![Section {
                            title: "Proposed".to_string(),
                            lines,
                        }],
                        Some(reason),
                        true,
                    )
                }
                Err(_) => cannot_say(act),
            }
        }
        "reject" => match psio::from_pssz::<(u64, String)>(&act.data) {
            Ok((_, reason)) => known(Vec::new(), Some(reason), true),
            Err(_) => cannot_say(act),
        },
        "approve" | "withdraw" | "sendPreApproved" => match psio::from_pssz::<(u64,)>(&act.data) {
            Ok(_) => line(),
            Err(_) => cannot_say(act),
        },
        "acceptInvite" | "declineInvite" | "refresh" => {
            match psio::from_pssz::<(AccountNumber,)>(&act.data) {
                Ok(_) => line(),
                Err(_) => cannot_say(act),
            }
        }
        "withdrawInvite" => match psio::from_pssz::<(AccountNumber, AccountNumber)>(&act.data) {
            Ok(_) => line(),
            Err(_) => cannot_say(act),
        },
        "newAccount" => {
            match psio::from_pssz::<(AccountNumber, u8, u8, Vec<PackedInvited>)>(&act.data) {
                Ok(_) => line(),
                Err(_) => cannot_say(act),
            }
        }
        _ => cannot_say(act),
    }
}

/// The line another service's own plugin says of its action (the host's `render-action`), where it says one:
/// none where the host only gave back the plain "service: method" (whole, or cut to the host's 60 characters),
/// or nothing. It is THAT SERVICE'S line: the page shows it as theirs, beside what `describe` says.
pub fn own_line(act: &Act, said: &str) -> Option<String> {
    let said = said.trim();
    let plain = format!("{}: {}", act.service, act.method);
    let cut: String = plain.chars().take(60).collect();
    if said.is_empty() || said == plain || said == cut {
        None
    } else {
        Some(said.to_string())
    }
}
