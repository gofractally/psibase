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
    if let Some(other) = actions.iter().find(|a| a.sender != account) {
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

/// The line of an action a proposal holds: its service and its method
/// (gofractally/psibase#2718 item 8). A METHOD IS A NUMBER: the text of the
/// number is the name in small letters where the name fits the number, and
/// `#` and the digits of a hash where it does not, which is no name. This
/// service's own method is said by its own spelling ([`method_name`]);
/// another's by the text of its number, and where that is no name the
/// line says the service alone (nothing gives a plugin another service's
/// spelling of its method).
pub fn sends_line(action: &Action) -> String {
    let service = action.service.to_string();
    let mut method = action.method.to_string();
    if service == SERVICE_NAME {
        method = method_name(&method);
    }
    if method.starts_with('#') {
        service
    } else {
        format!("{service} · {method}")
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

/// The page of this service's own site that shows the action in full.
pub fn detail(act: &Act) -> Option<String> {
    match method_name(&act.method).as_str() {
        "propose" => {
            psio::from_pssz::<(AccountNumber, Vec<Action>, String, Option<u32>)>(&act.data)
                .ok()
                .map(|(role, ..)| format!("/#/{role}/waiting"))
        }
        "setRecord" => {
            psio::from_pssz::<(AccountNumber, Vec<PackedMember>, u8, u8, bool, u32)>(&act.data)
                .ok()
                .map(|(role, ..)| format!("/#/{role}/people"))
        }
        "inviteMembers" => psio::from_pssz::<(AccountNumber, Vec<PackedInvite>)>(&act.data)
            .ok()
            .map(|(role, _)| format!("/#/{role}/people")),
        _ => None,
    }
}
