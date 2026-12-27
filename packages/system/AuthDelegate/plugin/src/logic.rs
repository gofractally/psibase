//! What the plugin decides and packs, with no host in it: the tests ask
//! these directly (`tests/logic.rs` includes this file).

use psibase::{AccountNumber, Action, MethodNumber};
use serde_json::Value;

pub const SERVICE_NAME: &str = "auth-delg";
/// The auth service of shared accounts (packages/system/MultiAuth).
pub const SHARED_ACCOUNTS: &str = "auth-multi";

/// The most actions one send holds. The supervisor's bound on what it
/// carries (`MAX_ACTIONS`, packages/user/Supervisor/ui/src/host/roles-wire.ts)
/// and the service's on `actAs` (`maxActAsActions`, AuthDelegate.hpp).
pub const MAX_ACTIONS: usize = 16;

/// The longest text `render` gives for one action, in characters. (The
/// host shows one line of 60: Supervisor plugin/roles-host.ts `MAX_HEADLINE`.)
pub const MAX_RENDERED: usize = 1024;

/// The app that adds `newAccount` to a transaction without the person
/// being asked first: Home's dock ("New account"). A name here must be an
/// account that a package of the chain makes: a name nothing makes is
/// anybody's to register, and the right would come with the name
/// (tools/basesdk/check-tree.py, caller-unmade).
pub const NEW_ACCOUNT_CALLERS: [&str; 1] = ["home"];

/// One action: who sends it, the service, the method, the packed arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Act {
    pub sender: String,
    pub service: String,
    pub method: String,
    pub data: Vec<u8>,
}

pub fn account_number(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name)
        .ok()
        .filter(|number| number.value != 0)
}

/// The `data` of an answer of `auth-delg+1`; an answer with errors, or
/// without data, is its words.
pub fn answer_data(json: &str) -> Result<Value, String> {
    let mut value: Value = serde_json::from_str(json).map_err(|_| "not an answer".to_string())?;
    if let Some(error) = value["errors"].get(0) {
        return Err(error["message"]
            .as_str()
            .unwrap_or("the service refused")
            .to_string());
    }
    if !value["data"].is_object() {
        return Err("no data".to_string());
    }
    Ok(value["data"].take())
}

/// The query `level` and `wrap` ask: what `person` may do as `account`,
/// and the auth service of `account`'s owner.
pub fn may_act_query(account: &str, person: &str) -> Option<String> {
    account_number(account)?;
    account_number(person)?;
    Some(format!(
        "query {{ mayAct(role: \"{account}\", person: \"{person}\") ownerAuth(account: \"{account}\") }}"
    ))
}

/// `person` owns the account, by the service's answer to `may_act_query`.
pub fn owns(data: &Value) -> bool {
    data["mayAct"].as_str() == Some("approve")
}

/// Why these actions cannot be what `account` sends through `parent`;
/// none: they can. `data`: the service's answer to
/// `may_act_query(account, parent)`.
pub fn unsendable(
    account: &str,
    parent: Option<&str>,
    actions: &[Act],
    data: &Value,
) -> Option<String> {
    let Some(parent) = parent else {
        return Some(format!(
            "{account} is sent by its owner, and nobody is there to send it."
        ));
    };
    if actions.is_empty() {
        return Some("Nothing to send.".to_string());
    }
    if actions.len() > MAX_ACTIONS {
        return Some(format!("Too many actions at once (at most {MAX_ACTIONS})."));
    }
    if actions.iter().any(|a| a.sender != account) {
        return Some(format!("Not every action is {account}'s to send."));
    }
    if !owns(data) {
        return Some(format!("{parent} does not own {account}."));
    }
    if data["ownerAuth"].as_str() == Some(SHARED_ACCOUNTS) {
        return Some(format!(
            "{account} is owned by the shared account {parent}; acting for it through a shared account is not built yet."
        ));
    }
    None
}

fn chain_action(act: &Act) -> Option<Action> {
    Some(Action {
        sender: account_number(&act.sender)?,
        service: account_number(&act.service)?,
        method: MethodNumber::from(act.method.as_str()),
        rawData: act.data.clone().into(),
    })
}

/// The one action the owner sends for `actions` of `account`:
/// `auth-delg::actAs(account, actions)`. The sender is the host's to write.
pub fn act_as(account: &str, actions: &[Act]) -> Result<Act, String> {
    let owned = account_number(account).ok_or_else(|| format!("{account:?} is not an account"))?;
    let list: Vec<Action> = actions
        .iter()
        .map(chain_action)
        .collect::<Option<_>>()
        .ok_or_else(|| "An action names something that is not an account.".to_string())?;
    Ok(Act {
        sender: String::new(),
        service: SERVICE_NAME.to_string(),
        method: "actAs".to_string(),
        data: psio::to_pssz(&(owned, list)),
    })
}

/// The actions inside an `actAs`, and the account they are sent as.
pub fn inside(act: &Act) -> Option<(AccountNumber, Vec<Action>)> {
    // (By the method's number: an action read from the chain has only that,
    // and its text form is lower case.)
    (act.service == SERVICE_NAME
        && MethodNumber::from(act.method.as_str()) == MethodNumber::from("actAs"))
    .then(|| psio::from_pssz::<(AccountNumber, Vec<Action>)>(&act.data).ok())
    .flatten()
}

fn cut(text: String) -> String {
    if text.chars().count() <= MAX_RENDERED {
        return text;
    }
    let mut short: String = text.chars().take(MAX_RENDERED - 1).collect();
    short.push('…');
    short
}

/// What one of auth-delg's own actions says: plain text, at most
/// `MAX_RENDERED` characters. An `actAs` names the account and EVERY
/// action inside it, in order, as "<service> · <method>" (the method as
/// the chain keeps it: in lower case); an `actAs` inside it is opened the
/// same way.
pub fn headline(act: &Act) -> String {
    let is = |name: &str| MethodNumber::from(act.method.as_str()) == MethodNumber::from(name);
    match act.method.as_str() {
        _ if is("actAs") => match inside(act) {
            Some((account, actions)) => {
                let lines: Vec<String> = actions
                    .iter()
                    .map(|inner| {
                        let nested = Act {
                            sender: inner.sender.to_string(),
                            service: inner.service.to_string(),
                            method: inner.method.to_string(),
                            data: inner.rawData.to_vec(),
                        };
                        if inside(&nested).is_some() {
                            format!("[{}]", headline(&nested))
                        } else {
                            format!("{} · {}", inner.service, inner.method)
                        }
                    })
                    .collect();
                cut(format!("As {account}: {}", lines.join("; ")))
            }
            None => "Act as an owned account (unreadable)".to_string(),
        },
        _ if is("newAccount") => "Create an account you own".to_string(),
        _ if is("setOwner") => match psio::from_pssz::<(AccountNumber,)>(&act.data) {
            Ok((owner,)) => format!("Give this account to {owner}"),
            Err(_) => "Give this account to another owner".to_string(),
        },
        method => format!(
            "auth-delg · {}",
            method.chars().take(40).collect::<String>()
        ),
    }
}
