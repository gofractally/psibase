//! What the plugin decides and packs, with no host in it: the tests ask
//! these directly (`tests/logic.rs` includes this file).

use psibase::{AccountNumber, Action, Checkers, Checksum256, Claim, MethodNumber};
use serde_json::Value;

/// A member's key as the record keeps it: a claim that names the key's checker BY ITS HASH. The 32 bytes
/// go into the claim as they are: they are its first member, `verifier`. A hash is no account's number,
/// and none is made from a name anywhere in this plugin. THE LIBRARY'S DEFINITION, and no copy of it: this
/// plugin links the library already.
pub use psibase::key_claim;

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

/// A member as a page names one: an account, or a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMember {
    pub account: Option<String>,
    /// A key's checker: the hash of the code that checks its signatures.
    ///
    /// 32 BYTES: A KEY THAT STAYS. The page read the hash with the key in the record and hands both back.
    /// It is taken as it was read, exactly 32 bytes (`set_record_proposal`), and is never replaced: not
    /// by the hash of the code a checker account holds now.
    ///
    /// NONE, WITH A KEY: A NEW KEY. No page works out a hash. The plugin gives the key the hash of the code
    /// that the checker account of the key's type holds now (`settle_new_keys`), before anything is
    /// packed.
    pub checker: Option<Vec<u8>>,
    /// The key as that code reads it.
    pub key: Option<Vec<u8>>,
    pub level: String,
    pub label: String,
}

/// Whether `member` is a NEW key: a key handed in with no checker.
pub fn is_new_key(member: &NewMember) -> bool {
    member.account.is_none()
        && member.checker.is_none()
        && member.key.as_ref().is_some_and(|key| !key.is_empty())
}

/// EVERY NEW KEY OF `members` IS GIVEN ITS CHECKER: the hash of the code that the default checker account
/// of the key's type holds now, by `checkers` (the node's list, `GET /common/checkers`, as the library
/// read it). The rule is the library's one function for a key that no auth service has stored yet
/// (`psibase::Checkers::for_key`: the `credentials` and `auth-recover` plugins form their claims by it);
/// it is called here, and there is no copy of it.
///
/// A key that came with a checker is not touched, whatever the list says of its type. Where the list has
/// no checker for a new key, nothing is settled: the words say why, and no hash is made up.
pub fn settle_new_keys(members: &mut [NewMember], checkers: &Checkers) -> Result<(), String> {
    let mut settled = Vec::new();
    for (at, member) in members.iter().enumerate() {
        if !is_new_key(member) {
            continue;
        }
        let key = member.key.as_deref().unwrap_or_default();
        let checker = checkers
            .for_key(key)
            .map_err(|why| format!("A new key cannot be made a member: {why}."))?;
        settled.push((at, checker));
    }
    for (at, checker) in settled {
        members[at].checker = Some(checker.to_vec());
    }
    Ok(())
}

/// What is said of 32 zero bytes where a hash stands: in a claim they mean "no code", so no key is checked
/// by them.
/// The node's list is refused for such an entry by its reader in the same words.
pub const ZERO_HASH: &str = "32 zero bytes, which name no code";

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
        packed.push(match (&member.account, &member.checker, &member.key) {
            (Some(name), None, None) => PackedMember {
                account: Some(
                    account_number(name).ok_or_else(|| format!("{name:?} is not an account"))?,
                ),
                key: None,
                level,
                label: member.label.clone(),
            },
            // A KEY: with its checker, which is the 32 bytes of a hash and nothing else.
            (None, Some(checker), Some(key)) => {
                let checker: Checksum256 = checker.as_slice().try_into().map_err(|_| {
                    format!(
                        "A key's checker is 32 bytes; this one is {}.",
                        checker.len()
                    )
                })?;
                if checker == [0; 32] {
                    return Err(format!("A key's checker is {ZERO_HASH}."));
                }
                if key.is_empty() {
                    return Err("A member's key is empty.".to_string());
                }
                PackedMember {
                    account: None,
                    key: Some(key_claim(&checker, key)),
                    level,
                    label: member.label.clone(),
                }
            }
            // (A new key has its checker by now: `settle_new_keys`. One that reaches this has none.)
            (None, None, Some(_)) => {
                return Err(
                    "A key needs its checker: the 32 bytes that name the code that checks it."
                        .to_string(),
                )
            }
            (None, Some(_), None) => return Err("A checker was given without a key.".to_string()),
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
    const KNOWN: [&str; 16] = [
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
        "claimOwner",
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
///
/// THE LIST IS A COPY OF THE SERVICE'S (`is_control_pattern` in
/// `../../service/src/lib.rs`), a service and its names a line, and a name
/// is an action by its number, as the service takes it. The test
/// `tests/control_list.rs` reads both and fails where either has a name
/// the other lacks: a name is added in both places.
pub fn is_control(actions: &[Act]) -> bool {
    // control list: begin
    const LIST: &[(&str, &[&str])] = &[
        ("auth-multi", &["setRecord", "setDefiner", "inviteMembers"]),
        ("accounts", &["setAuthServ", "setActAs", "claimOwner"]),
        ("transact", &["runAs"]),
        ("auth-delg", &["setOwner"]),
        ("auth-sig", &["setKeys"]),
        ("auth-dyn", &["set_mgmt"]),
    ];
    // control list: end
    actions.iter().any(|a| {
        let method = MethodNumber::from(a.method.as_str());
        LIST.iter().any(|(service, names)| {
            a.service == *service && names.iter().any(|name| method == MethodNumber::from(*name))
        })
    })
}

/// How many approvals these actions need by the record as the query gave it.
///
/// A RECORD THAT GIVES NO NUMBER FOR IT, OR ONE THAT IS NONE, CANNOT BE READ: the words say which field.
/// No record needs 0 approvals (0 keys would then be "enough" of them), and none needs more than it can
/// have members; a missing number is not taken for either.
pub fn needed_for(record: &Value, actions: &[Act]) -> Result<u8, String> {
    let field = if is_control(actions) {
        "controlNeeded"
    } else {
        "approvalsNeeded"
    };
    let needed = record[field]
        .as_u64()
        .ok_or_else(|| format!("it gives no number for `{field}`"))?;
    match u8::try_from(needed) {
        Ok(needed) if needed > 0 => Ok(needed),
        _ => Err(format!("`{field}` is {needed}")),
    }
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

/// A key's checker as the query service answers it: the hash of the code that checks the key, its 32 bytes
/// (a list of 32 numbers in the answer's text, as every list of bytes is there). Anything else is refused,
/// in words: nothing, text (text is never taken for a hash), a list of another length, a number that is
/// no byte; and 32 ZERO BYTES, which a record cannot hold for a key (they name no code).
pub fn checker_of(value: &Value) -> Result<Checksum256, String> {
    let not_32 = || "its checker is not 32 bytes".to_string();
    let bytes = value.as_array().ok_or_else(not_32)?;
    let mut hash = [0u8; 32];
    if bytes.len() != hash.len() {
        return Err(not_32());
    }
    for (byte, said) in hash.iter_mut().zip(bytes) {
        *byte = said
            .as_u64()
            .and_then(|said| u8::try_from(said).ok())
            .ok_or_else(not_32)?;
    }
    if hash == [0; 32] {
        return Err(format!("its checker is {ZERO_HASH}"));
    }
    Ok(hash.into())
}

/// A member's key as the query service answers it, if the member is a key: (its checker's hash, its
/// bytes). `Ok(None)`: an account (no checker and no key). Anything else is no member that can be read,
/// and the words say what is wrong with it: half a key, a checker that is no hash, a key that is no bytes.
pub fn member_key(member: &Value) -> Result<Option<(Checksum256, Vec<u8>)>, String> {
    let key = match &member["key"] {
        Value::Null => "",
        Value::String(key) => key.as_str(),
        _ => return Err("its key is not bytes".to_string()),
    };
    match (&member["checker"], key.is_empty()) {
        (Value::Null, true) => Ok(None),
        (Value::Null, false) => Err("it is a key without its checker".to_string()),
        (_, true) => Err("it has a checker and no key".to_string()),
        (checker, false) => Ok(Some((
            checker_of(checker)?,
            unhex(key).ok_or_else(|| "its key is not bytes".to_string())?,
        ))),
    }
}

/// The members of a record that are keys and may approve: (the checker's hash, the key).
///
/// A MEMBER THAT CANNOT BE READ IS NOT SKIPPED. A key that is left out is a key this device is then
/// thought not to hold, and the send goes by proposal as if that had been looked at. The record is
/// refused whole instead, and the words say which member (counted from 1, in the record's order) and
/// what is wrong with it.
pub fn key_members(record: &Value) -> Result<Vec<(Checksum256, Vec<u8>)>, String> {
    let mut keys = Vec::new();
    for (at, member) in record["members"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let said = |why: String| format!("member {}: {why}", at + 1);
        match member["level"].as_str() {
            Some("approve") => {}
            // Whoever may not approve is no key to sign with, whatever it is.
            Some(level) if level_number(level).is_some() => continue,
            _ => return Err(said("its level cannot be read".to_string())),
        }
        if let Some(key) = member_key(member).map_err(said)? {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// HOW WHOEVER ASKS STANDS TO AN ACCOUNT, by the query service's own word for it (`standing(account)`):
/// the five words of `auth_multi_core::Standing` (two workspaces, one set of words; a test holds this
/// copy to that text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Nobody is signed in where the service was asked.
    NoSession,
    /// The service holds no record of the account.
    NoRecord,
    /// There is a record, it is not public, and whoever asks is not one of its people.
    NotMember,
    /// The record is public and whoever asks is not one of its people: it is shown without them.
    Public,
    /// Whoever asks is one of its people, or the account.
    Member,
}

impl Standing {
    pub const WORDS: [(&'static str, Standing); 5] = [
        ("no-session", Standing::NoSession),
        ("no-record", Standing::NoRecord),
        ("not-member", Standing::NotMember),
        ("public", Standing::Public),
        ("member", Standing::Member),
    ];

    /// The standing the `data` of an answer to `standing(account)` says; none: it says none of the five.
    pub fn of_answer(data: &Value) -> Option<Standing> {
        let word = data["standing"].as_str()?;
        Standing::WORDS
            .iter()
            .find(|(known, _)| *known == word)
            .map(|(_, standing)| *standing)
    }
}

/// What the query service is asked for an account's record: the fields `fields` of it.
pub fn record_query(account: &str, fields: &str) -> String {
    format!("query {{ record(account: \"{account}\") {{ {fields} }} }}")
}

/// What it is asked for how whoever asks stands to the account.
pub fn standing_query(account: &str) -> String {
    format!("query {{ standing(account: \"{account}\") }}")
}

/// WHAT A READ OF AN ACCOUNT'S RECORD CAME TO. One of these, and each is said as what it is: only
/// `NotMember` and `Public` are "this is not shown to you", and only the service's own answer makes them.
#[derive(Debug, Clone, PartialEq)]
pub enum Asked {
    /// The record, as the service answered it to somebody it shows it to.
    Shown(Value),
    /// The record of a public account, answered WITHOUT its people to somebody who is not one of them.
    Public(Value),
    /// The service does not show the record to whoever asks: they are not one of its people.
    NotMember,
    /// The service holds no record of the account.
    NoRecord,
    /// The service was asked with nobody signed in.
    NoSession,
    /// The read failed, or what came cannot be told for any of the above: the words of it.
    Failed(String),
}

/// WHAT THE READ OF A RECORD CAME TO (`Asked`), from the one or two things asked.
///
/// `record`: the `record` of the answer to `record_query`, or the words that query failed with. (The
/// host hands a query whose field was refused back as a failure, with the refusal inside its own
/// sentence: a refusal and a failed run arrive the same way.)
///
/// `standing`: asks `standing_query` and gives the `data` of its answer. It is called only where the
/// record did not come in full: where the query failed, and where the record came without its people.
///
/// NO WORDS ARE READ FOR WHAT THEY SAY. Whether the record is not shown to whoever asks, or there is none,
/// or nobody is signed in, is the service's ANSWER to `standing`, a value. Words that a read failed with
/// are only ever passed on as the words of a failed read, whatever they contain: a run that failed (a
/// definer that aborts, a node that is not reached) answers no `standing`, so it is never taken for "this
/// is not shown to you". And where the service says the record IS shown, and it did not come, the read
/// failed.
pub fn asked(
    record: Result<Value, String>,
    standing: impl FnOnce() -> Result<Value, String>,
) -> Asked {
    let record = match record {
        Ok(record) if record["membersHidden"] != true => return Asked::Shown(record),
        other => other,
    };
    let said = standing();
    let standing = said.as_ref().ok().and_then(Standing::of_answer);
    match (record, standing) {
        // It came without its people.
        (Ok(record), Some(Standing::Public)) => Asked::Public(record),
        (Ok(_), Some(Standing::NoSession)) => Asked::NoSession,
        (Ok(_), _) => Asked::Failed(match said {
            Ok(data) => format!(
                "it came without its people, and the service does not say why (standing: {})",
                data["standing"]
            ),
            Err(why) => format!("it came without its people, and why could not be read ({why})"),
        }),
        // It did not come.
        (Err(_), Some(Standing::NotMember)) => Asked::NotMember,
        (Err(_), Some(Standing::NoRecord)) => Asked::NoRecord,
        (Err(_), Some(Standing::NoSession)) => Asked::NoSession,
        (Err(why), _) => Asked::Failed(why),
    }
}

/// What is said of a record that was not read because nobody is signed in where the service was asked.
pub const NOT_SIGNED_IN: &str = "you are not signed in to the shared-account service";

/// What `wrap` refuses with where the send goes by proposal and no account is there to make it. Where
/// something of the account's own keys could not be read (`unread`, of `own_keys`), that is said too: the
/// person may be at the bottom with a device that holds the keys.
pub fn nobody_proposes(account: &str, unread: Option<&str>) -> String {
    let said = format!("{account} sends by proposal, and nobody is there to propose it.");
    match unread {
        Some(unread) => format!("{said} ({unread}.)"),
        None => said,
    }
}

/// The fields `own_keys` reads: what the plugin asks the query service for.
pub const OWN_KEYS_FIELDS: &str =
    "members { checker key level } approvalsNeeded controlNeeded membersHidden";

/// What `wrap` does about the account's own keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnKeys {
    /// This device holds enough of them: the send ends here, signed with at least `needed` of `keys`.
    Sign {
        keys: Vec<(Checksum256, Vec<u8>)>,
        needed: u8,
    },
    /// By proposal. `unread` is none where everything was read and the keys are not enough (the record
    /// has too few, or this device holds too few). Otherwise it says WHAT WAS NOT READ, AND WHY: the
    /// send still goes by proposal, and those words go with it. EACH STATE HAS A SENTENCE OF ITS OWN,
    /// as in the caution of a description and in the rule: a read that failed ("could not be read") is
    /// not a record that was answered and cannot be read ("was answered and cannot be read"), whatever
    /// stands in the brackets.
    Propose { unread: Option<String> },
}

/// Whether what `account` sends is signed with its own keys or goes by proposal.
///
/// `record`: what the read of the account's record came to (`asked`). `vault_holds`: how many of the
/// keys it is handed this device holds, or the words that read failed with; it is asked only where the
/// record has enough keys.
///
/// NOTHING THAT FAILED IS TAKEN FOR AN ANSWER. A record that was not read is not a record without keys,
/// a member that cannot be read is not a member that is no key, a record without its number is not a
/// record that needs none, and a vault that did not answer is not a vault that holds none. Each of them
/// still ends in a proposal (the person can go on), and each is said. So is a record the service has
/// none of, and one it was asked for with nobody signed in.
/// AND NOTHING THAT WAS ANSWERED IS SAID AS A FAILURE: a record the service does not show to whoever
/// asks, because they are not one of its people (`Asked::NotMember`, `Asked::Public`), is a proposal
/// with nothing to say. Somebody who acts through a role is not one of the people of the account behind
/// it.
pub fn own_keys(
    account: &str,
    record: &Asked,
    actions: &[Act],
    vault_holds: impl FnOnce(&[(Checksum256, Vec<u8>)]) -> Result<u8, String>,
) -> OwnKeys {
    let said = |what: String| OwnKeys::Propose {
        unread: Some(format!("{account} sends by proposal here: {what}")),
    };
    let unread = |what: &str, why: &str| said(format!("{what} could not be read ({why})"));
    // (Not a read that failed: the record came, and it is what cannot be read.)
    let broken = |why: &str| {
        said(format!(
            "its record was answered and cannot be read ({why})"
        ))
    };
    let record = match record {
        Asked::Shown(record) => record,
        // Not one of its people: no key of it is known here, and nothing failed.
        Asked::NotMember | Asked::Public(_) => return OwnKeys::Propose { unread: None },
        Asked::NoSession => {
            return said(format!("its record was not shown, because {NOT_SIGNED_IN}"))
        }
        Asked::NoRecord => {
            return said("the shared-account service has no record of it".to_string())
        }
        Asked::Failed(why) => return unread("its record", why),
    };
    let keys = match key_members(record) {
        Ok(keys) => keys,
        Err(why) => return broken(&why),
    };
    let needed = match needed_for(record, actions) {
        Ok(needed) => needed,
        Err(why) => return broken(&why),
    };
    if keys.len() < needed as usize {
        return OwnKeys::Propose { unread: None };
    }
    match vault_holds(&keys) {
        Ok(held) if held >= needed => OwnKeys::Sign { keys, needed },
        Ok(_) => OwnKeys::Propose { unread: None },
        Err(why) => unread("which of its keys this device holds", &why),
    }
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

/// Who a member is: an account, a key (the hash of its checker's code and the key as that code reads it), or
/// what the service would refuse (both, or neither). A key is the same member only under the same hash: the
/// same bytes under another checker's hash are another member to the service. To a person they are THE SAME
/// KEY, checked by other code, and a description says that (`rechecked_line`); it never shows the two as
/// two lines that read alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    pub account: Option<String>,
    pub key: Option<(Checksum256, Vec<u8>)>,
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

    /// The member, where it is a key and nothing else: the hash of its checker's code, and its bytes.
    fn only_key(&self) -> Option<(&Checksum256, &[u8])> {
        match (&self.account, &self.key) {
            (None, Some((hash, bytes))) => Some((hash, bytes)),
            _ => None,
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
pub const RECORD_NOW_FIELDS: &str = "members { account checker key level label } membersHidden definedBy approvalsNeeded approvers public controlNeeded lifetime";

/// The record of `account` as the query service gave it IN FULL (`RECORD_NOW_FIELDS`; `Asked::Shown`).
///
/// `Err`: THE RECORD WAS ANSWERED AND CANNOT BE READ, and the words say what of it: nothing where a
/// record should be; its people hidden, though it came as shown; a member (counted from 1, in the
/// record's order) that is half a key, or both an account and a key, or neither, or whose level or
/// checker cannot be read; a number that is not there. A BROKEN RECORD DOES NOT READ THE SAME AS ONE THAT
/// IS NOT SHOWN: nothing is compared with half a record, and whoever approves is told why. (A record that
/// is not shown never reaches this: `asked` tells it by the service's own word.)
pub fn record_now(account: &str, record: &Value) -> Result<RecordNow, String> {
    if record.is_null() {
        return Err("no record was answered".to_string());
    }
    match record["membersHidden"].as_bool() {
        Some(true) => return Err("its people are hidden".to_string()),
        Some(false) => {}
        None => return Err("it does not say whether its people are hidden".to_string()),
    }
    let number = |field: &str| {
        record[field]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| format!("it gives no number for `{field}`"))
    };
    let text = |value: &Value| value.as_str().filter(|t| !t.is_empty()).map(str::to_string);
    let mut members = Vec::new();
    for (at, member) in record["members"]
        .as_array()
        .ok_or_else(|| "it has no list of members".to_string())?
        .iter()
        .enumerate()
    {
        let said = |why: &str| format!("member {}: {why}", at + 1);
        // A key: its checker's 32 bytes and its bytes, both. An account: neither. Half a key, or a
        // checker that is not the 32 bytes of a hash, and the member cannot be read.
        let who = Who {
            account: text(&member["account"]),
            key: member_key(member).map_err(|why| said(&why))?,
        };
        match (&who.account, &who.key) {
            (Some(_), Some(_)) => return Err(said("it is both an account and a key")),
            (None, None) => return Err(said("it is neither an account nor a key")),
            _ => {}
        }
        members.push(Person {
            who,
            level: member["level"]
                .as_str()
                .and_then(level_number)
                .ok_or_else(|| said("its level cannot be read"))?,
            label: member["label"]
                .as_str()
                .ok_or_else(|| said("its label cannot be read"))?
                .to_string(),
        });
    }
    Ok(RecordNow {
        account: account.to_string(),
        members,
        needed: number("approvalsNeeded")?,
        approvers: number("approvers")?,
        control: number("controlNeeded")?,
        public: record["public"]
            .as_bool()
            .ok_or_else(|| "it does not say whether it is public".to_string())?,
        lifetime: number("lifetime")?,
        definer: text(&record["definedBy"]),
    })
}

/// The rule of an account as the ask page states it: how many of how many approvers, and how long a
/// proposal stays open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleNow {
    pub needed: u8,
    pub approvers: u8,
    pub lifetime: u32,
}

/// The fields `rule_of` reads: what the plugin asks the query service for.
pub const RULE_FIELDS: &str = "approvalsNeeded approvers lifetime";

/// THE RULE OF `account`, from what the read of its record came to (`asked`, with `RULE_FIELDS`).
///
/// `Ok(None)`: the account's rule is NOT SHOWN to whoever asks, by the service's own word: they are not
/// one of its people (`Asked::NotMember`). The ask page then says that the account's approvers decide,
/// which is true of every account here. (The rule of a public account is shown to anybody.)
///
/// `Err`: THE RULE WAS NOT READ, in words: the read failed (the words it failed with); the record was
/// answered without one of its numbers; nobody is signed in where the service was asked; the service has
/// no record of the account. NONE OF THESE IS "NOT SHOWN": the page is handed the failure, and does not
/// state a rule, or the lack of one, that nobody read.
pub fn rule_of(account: &str, asked: &Asked) -> Result<Option<RuleNow>, String> {
    let record = match asked {
        Asked::Shown(record) | Asked::Public(record) => record,
        Asked::NotMember => return Ok(None),
        Asked::NoSession => return Err(format!("{account}'s rule was not shown: {NOT_SIGNED_IN}")),
        Asked::NoRecord => {
            return Err(format!(
                "{account} has no rule here: the shared-account service has no record of it"
            ))
        }
        Asked::Failed(why) => return Err(format!("{account}'s rule could not be read: {why}")),
    };
    let broken = |what: String| format!("{account}'s rule was answered and cannot be read: {what}");
    let number = |field: &str| {
        record[field]
            .as_u64()
            .ok_or_else(|| broken(format!("it gives no number for `{field}`")))
    };
    let small = |field: &str| {
        let n = number(field)?;
        u8::try_from(n).map_err(|_| broken(format!("`{field}` is {n}")))
    };
    let lifetime = number("lifetime")?;
    Ok(Some(RuleNow {
        needed: small("approvalsNeeded")?,
        approvers: small("approvers")?,
        lifetime: u32::try_from(lifetime)
            .map_err(|_| broken(format!("`lifetime` is {lifetime}")))?,
    }))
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
    /// False: the action changes a record, and no line says what differs from that record as it is now,
    /// because there was none to compare with. WHAT THE EXPORT ANSWERS THEN SAYS SO, AND WHY, in a caution
    /// (`describe_asked`): in every case. True of every action that changes no record, and of one this
    /// decoder cannot say anything about (nothing of it is described, so nothing is left uncompared).
    pub compared: bool,
}

/// What is said of somebody who is not in the record now.
pub const NOT_IN_IT: &str = "Not in it";
/// What is said of somebody the record would no longer hold.
pub const TAKEN_OUT: &str = "Taken out";
/// Who names the members where no service does.
pub const OWN_LIST: &str = "Its own list";

/// THE RECORD AN ACTION IS COMPARED WITH, from what the read of it came to (`asked`, with
/// `RECORD_NOW_FIELDS`): the record, where it was answered in full and can be read.
///
/// `Err`: THERE IS NONE TO COMPARE WITH, AND THE WORDS SAY WHY, for whoever approves. Every case has its
/// sentence, and each says that nothing was compared: the read failed (the words it failed with); the
/// record was answered but cannot be read (what of it); nobody is signed in where the service was asked;
/// the service has no record of the account; AND the record is not shown to this person, whole
/// (`Asked::NotMember`) or without its people (`Asked::Public`). That last is no failure, and it is said
/// all the same: where it was passed over in silence, a change that takes a key out or brings one in was
/// approved by somebody who was never told that they could not see what it changes.
pub fn record_to_compare(account: &str, asked: &Asked) -> Result<RecordNow, String> {
    let not_compared = "what this would change is not compared with it.";
    let not_shown = |what: &str| {
        format!("What this would change could not be compared with {account}'s record ({what}).")
    };
    Err(match asked {
        Asked::Shown(record) => match record_now(account, record) {
            Ok(now) => return Ok(now),
            Err(what) => format!(
                "{account}'s record as it is now was answered and cannot be read ({what}): {not_compared}"
            ),
        },
        Asked::NotMember => not_shown("you are not shown it"),
        Asked::Public(_) => not_shown("you are not shown who is in it"),
        Asked::NoSession => format!(
            "{account}'s record as it is now was not shown, because {NOT_SIGNED_IN}: {not_compared}"
        ),
        Asked::NoRecord => format!(
            "The shared-account service has no record of {account}: there is nothing to compare what this would change with."
        ),
        Asked::Failed(why) => format!(
            "{account}'s record as it is now could not be read ({why}): {not_compared}"
        ),
    })
}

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
                .map(|key| (key.verifier, key.rawData.to_vec())),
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

/// THE SAME KEY, TO BE CHECKED BY OTHER CODE: the one line of a key the record holds now under the hash
/// of one code (`old`) and would hold under that of another (`person`), in place of it.
///
/// To the service these are two members, one taken out and one brought in. Told so, they are two lines
/// that name the same key, and whoever approves reads that nothing happens to it. What happens is that
/// OTHER CODE WOULD DECIDE WHETHER A SIGNATURE OF THIS KEY HOLDS, and that is what the line says, with the
/// hash of the code it would be and of the code it is now.
fn rechecked_line(person: &Person, old: &Person) -> Line {
    let code = |who: &Who| {
        who.only_key()
            .map(|(hash, _)| hex(&hash[..]))
            .unwrap_or_default()
    };
    Line {
        name: person.who.name(),
        value: format!(
            "{}. The same key, to be checked by other code than now: {}",
            level_word(person.level),
            code(&person.who)
        ),
        now: Some(format!(
            "{}. Checked by code {}",
            level_word(old.level),
            code(&old.who)
        )),
        change: Change::Changed,
        label: person.label.clone(),
        label_now: (old.label != person.label).then(|| old.label.clone()),
    }
}

/// A `setRecord` in full: the people as they would be (each one, changed or not), who would no longer be in
/// it, how many are keys, the approvals a send and a change of control would need, whether anyone may look, and
/// how long proposals stay open. Where the record as it is now is known, every line that differs from it says
/// what it is now.
///
/// A KEY IS NEVER TWO LINES THAT READ ALIKE. A key the record would hold under the hash of other code than
/// it holds it under now, in place of that one, is one line that says so (`rechecked_line`). And where the
/// same key's bytes still stand on more than one line (kept under one hash and brought in under another;
/// listed twice), each of those lines names the hash of its code.
fn set_record_sections(record: &SetRecord, now: Option<&RecordNow>) -> Vec<Section> {
    let (_, members, needed, control, public, lifetime) = record;
    let people: Vec<Person> = members.iter().map(person_of).collect();
    let before = now.map(|record| &record.members[..]);
    // Who the record would no longer hold.
    let mut gone: Vec<&Person> = before
        .into_iter()
        .flatten()
        .filter(|old| !people.iter().any(|person| person.who == old.who))
        .collect();
    // For each of the people as they would be: the member this key is now, under another hash, where the
    // record would hold the one in place of the other. (A key the record keeps as it is has no such.)
    let rechecked: Vec<Option<&Person>> = people
        .iter()
        .map(|person| {
            let (_, bytes) = person.who.only_key()?;
            if before?.iter().any(|old| old.who == person.who) {
                return None;
            }
            let at = gone
                .iter()
                .position(|old| old.who.only_key().is_some_and(|(_, old)| old == bytes))?;
            Some(gone.remove(at))
        })
        .collect();
    // The name of a line about one member: a key whose bytes stand on another line too says its code.
    let name = |who: &Who| match who.only_key() {
        Some((hash, bytes))
            if people
                .iter()
                .chain(gone.iter().copied())
                .filter(|other| {
                    other
                        .who
                        .only_key()
                        .is_some_and(|(_, other)| other == bytes)
                })
                .count()
                > 1 =>
        {
            format!("{} (checked by code {})", who.name(), hex(&hash[..]))
        }
        _ => who.name(),
    };
    let mut lines: Vec<Line> = people
        .iter()
        .zip(&rechecked)
        .map(|(person, old)| Line {
            name: name(&person.who),
            ..match old {
                Some(old) => rechecked_line(person, old),
                None => person_line(person, before),
            }
        })
        .collect();
    for old in &gone {
        lines.push(Line {
            name: name(&old.who),
            value: TAKEN_OUT.to_string(),
            now: Some(level_word(old.level)),
            change: Change::Removed,
            label: old.label.clone(),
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
        // (Nothing of it is described, so nothing is left uncompared: `Described::compared`.)
        compared: true,
        ..Described::default()
    }
}

/// WHAT THE EXPORT `describe` ANSWERS: what one action would do (`describe`), against the record as it is
/// now of the account whose record it changes. `ask`: reads that record (the account is its argument) and
/// says what the read came to; it is called only for an action that changes a record.
///
/// WHERE NOTHING WAS COMPARED, THE DESCRIPTION SAYS SO, AND WHY, IN EVERY CASE: `compared` is false only
/// together with the caution of `record_to_compare`, which has a sentence for each reason, "you are not
/// shown it" among them. No case is left in which a person approves a change of a record and is not told
/// that what it changes was not set against what is there.
pub fn describe_asked(act: &Act, ask: impl FnOnce(&str) -> Asked) -> Described {
    let Some(account) = compared_account(act) else {
        return describe(act, None);
    };
    match record_to_compare(&account, &ask(&account)) {
        Ok(now) => describe(act, Some(&now)),
        Err(why) => {
            let mut said = describe(act, None);
            said.cautions.push(why);
            said
        }
    }
}

/// WHAT ONE ACTION WOULD DO: its lines. `now`: the record, as it is now, of the account whose record the
/// action changes (`compared_account`); a record of another account is not compared with. None: there is
/// none to compare with, and WHY is the caller's to say (`describe_asked`, which the export answers with).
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
