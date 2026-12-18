//! What the plugin decides and packs, with no host in it: the tests ask
//! these directly (`tests/logic.rs` includes this file).

use psibase::{AccountNumber, Action, MethodNumber};
use serde_json::Value;

pub const SERVICE_NAME: &str = "auth-delg";
/// The auth service of an account with keys of its own
/// (packages/system/AuthSig): the one kind of owner whose one key signs
/// for the accounts it owns.
pub const KEYED_ACCOUNTS: &str = "auth-sig";

/// What `wrap`, the claim and the proof say of an account whose top owner
/// is not under `KEYED_ACCOUNTS` (a shared account, say): how such an owner
/// acts for an account it owns is not decided, and nothing is built for it
/// here (see `signs_alone`).
pub const NOT_ONE_KEY: &str =
    "this account's owner needs several approvals; acting for it from here is not available yet";

/// The most actions one send holds. The supervisor's bound on what it
/// carries (`MAX_ACTIONS`, packages/user/Supervisor/ui/src/host/roles-wire.ts)
/// and the service's on `actAs` (`maxActAsActions`, AuthDelegate.hpp).
pub const MAX_ACTIONS: usize = 16;

/// The most owners between an account and the one whose own auth service
/// answers for it: the service's bound (`maxOwnerSteps`, AuthDelegate.hpp).
pub const MAX_OWNER_STEPS: usize = 5;

/// The longest text `render` gives for one action, in characters. (The
/// host shows one line of 60: Supervisor plugin/roles-host.ts `MAX_HEADLINE`.)
pub const MAX_RENDERED: usize = 1024;

/// The apps that add `newAccount` to a transaction without the person
/// being asked first: Workshop, and Home's dock ("New account").
pub const NEW_ACCOUNT_CALLERS: [&str; 2] = ["workshop", "home"];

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

/// The query `level` asks: what `person` may do as `account`.
pub fn may_act_query(account: &str, person: &str) -> Option<String> {
    account_number(account)?;
    account_number(person)?;
    Some(format!(
        "query {{ mayAct(role: \"{account}\", person: \"{person}\") }}"
    ))
}

const OWNER_CHAIN: &str = "{ owners authService more }";

/// The query `wrap` asks: what `parent` may do as `account`, and the chain
/// of owners above `account`.
pub fn wrap_query(account: &str, parent: &str) -> Option<String> {
    account_number(account)?;
    account_number(parent)?;
    Some(format!(
        "query {{ mayAct(role: \"{account}\", person: \"{parent}\") ownerChain(account: \"{account}\") {OWNER_CHAIN} }}"
    ))
}

/// The query the claim and the proof ask: the chain of owners above `account`.
pub fn owner_chain_query(account: &str) -> Option<String> {
    account_number(account)?;
    Some(format!(
        "query {{ ownerChain(account: \"{account}\") {OWNER_CHAIN} }}"
    ))
}

/// The account whose own auth service answers for an owned account: the
/// top of its chain of owners.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answerer {
    pub account: String,
    pub auth_service: String,
}

/// Who answers for `account`, by the service's answer to a query with
/// `ownerChain` in it; or why nobody does, in words for the person.
///
/// The chain is followed as the service follows it for a transaction sent
/// as `account` (`checkAuthSys`): owner above owner while each is itself an
/// owned account, at most `MAX_OWNER_STEPS` of them.
pub fn answerer(account: &str, data: &Value) -> Result<Answerer, String> {
    let chain = &data["ownerChain"];
    let unreadable = || format!("The owners of {account} could not be read.");
    let owners: Vec<&str> = chain["owners"]
        .as_array()
        .ok_or_else(unreadable)?
        .iter()
        .map(|owner| owner.as_str().filter(|name| account_number(name).is_some()))
        .collect::<Option<_>>()
        .ok_or_else(unreadable)?;
    let more = chain["more"].as_bool().ok_or_else(unreadable)?;
    if more || owners.len() > MAX_OWNER_STEPS {
        return Err(format!(
            "{account} is owned through more than {MAX_OWNER_STEPS} accounts, one above another; that is further than is followed."
        ));
    }
    let Some(top) = owners.last() else {
        return Err(format!("{account} has no owner."));
    };
    let Some(auth_service) = chain["authService"]
        .as_str()
        .filter(|name| account_number(name).is_some())
    else {
        return Err(format!(
            "Nobody answers for {account}: {top} has no owner and is not an account of its own."
        ));
    };
    if auth_service == SERVICE_NAME {
        return Err(unreadable());
    }
    Ok(Answerer {
        account: top.to_string(),
        auth_service: auth_service.to_string(),
    })
}

/// The plugin that puts together the transaction the person approved.
pub const TRANSACT: &str = "transact";

/// The claim and the proof of an owned account are asked by the transact
/// plugin and by nobody else: the proof ends in a signature by the OWNER's
/// key (auth-sig's plugin lets this plugin ask for it, and rests on this
/// check: packages/system/AuthSig/plugin/src/callers.rs).
pub fn only_transact(sender: &str) -> bool {
    sender == TRANSACT
}

/// What the claim and the proof say when the top owner of an owned account
/// is not the account signed in on this device now.
pub const NOT_SIGNED_IN_OWNER: &str = "this account's owner is not the account signed in here";

/// THE OWNER THAT SIGNS IS THE PERSON SIGNED IN HERE, and nobody else.
///
/// The host's key store signs for any public key it keeps, and it keeps
/// the keys of EVERY account signed in and unlocked on this device (a
/// person with two accounts here has two). Nothing in its request names an
/// account. So that an owned account is never signed for with the key of
/// another account kept here, the claim and the proof are given only when
/// the top of the chain of owners IS the account the host says is signed
/// in (`host:accounts/api.get-current-user`); none signed in: refused.
pub fn signed_in_owner<'a>(
    owner: &'a Answerer,
    signed_in: Option<&str>,
) -> Result<&'a Answerer, String> {
    match signed_in {
        Some(person) if person == owner.account => Ok(owner),
        _ => Err(NOT_SIGNED_IN_OWNER.to_string()),
    }
}

/// The account was entered through `parent`: `parent` is its owner, the
/// first of its chain of owners (by the service's answer to `wrap_query`).
pub fn entered_through(data: &Value, parent: &str) -> bool {
    data["ownerChain"]["owners"][0].as_str() == Some(parent)
}

/// What is asked of the owner's auth plugin for the proof of an owned
/// account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofAsk {
    /// The plugin asked: `plugin` of this service, its interface `interface`.
    pub service: String,
    pub plugin: &'static str,
    pub interface: &'static str,
    /// Under whose name: the owner that answers.
    pub account: String,
    /// The hash to sign: THE ONE THIS PLUGIN WAS GIVEN, byte for byte.
    pub hash: Vec<u8>,
}

/// The proof's ask, passed on: to the plugin of `owner`'s auth service,
/// under `owner`'s name, with the hash as it was given. NO ASK IS MADE
/// unless `owner` is the account signed in here (`signed_in_owner`): its
/// words are answered instead.
pub fn proof_ask(
    owner: &Answerer,
    signed_in: Option<&str>,
    hash: &[u8],
) -> Result<ProofAsk, String> {
    let owner = signed_in_owner(owner, signed_in)?;
    Ok(ProofAsk {
        service: owner.auth_service.clone(),
        plugin: "plugin",
        interface: "transact-hook-user-auth",
        account: owner.account.clone(),
        hash: hash.to_vec(),
    })
}

/// The owner's one key signs for the accounts it owns: it is under
/// `KEYED_ACCOUNTS`. Any other owner (a shared account, say) is answered
/// `NOT_ONE_KEY` for now.
///
/// (WHERE THE OTHER CASE GOES, when it is decided: such an owner sends
/// `act_as(account, actions)` as its own action, so `wrap` would answer
/// that one action for the owner's own layer to wrap, a proposal there.)
pub fn signs_alone(owner: &Answerer) -> bool {
    owner.auth_service == KEYED_ACCOUNTS
}

/// `person` owns the account, by the service's answer to a query with
/// `mayAct` in it.
pub fn owns(data: &Value) -> bool {
    data["mayAct"].as_str() == Some("approve")
}

/// Why these actions cannot be what `account` sends, entered through
/// `parent`; none: they can. `data`: the service's answer to
/// `wrap_query(account, parent)`.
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
    if !owns(data) || !entered_through(data, parent) {
        return Some(format!("{parent} does not own {account}."));
    }
    None
}

// (Not called by `wrap` yet: see `signs_alone`.)
#[allow(dead_code)]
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
#[allow(dead_code)]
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
