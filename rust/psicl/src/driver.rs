//! What drives a broker in psicl: the host's services (the network, the
//! event socket, the vault, the device's storage, the user) behind the
//! broker's host calls, and the loop that waits for whichever comes next.
//!
//! One driver is one session: one user on one network.

use crate::apps::Apps;
use crate::config::{write_private, Home};
use crate::events::{self, Connection, Head};
use crate::node::Node;
use crate::vaultd::{SignFor, VaultClient};
use crate::views::{SeatId, Views};
use anyhow::{anyhow, Result};
use psibase::{AccountNumber, TimePointSec, Transaction};
use psibase_broker::broker::{
    Asker, Broker, HostCall, Kind, Presentation, Submit, SubmitCall, TxAction, DISMISS, PRESENT,
};
use psibase_client_plugin::envelope::{NEXT, OK};
use psibase_client_plugin::host::{self, api::args, Evidence};
use psibase_client_plugin::names;
use psibase_client_plugin::store::Store;
use psibase_client_plugin::term::{self, Frame};
use psibase_client_plugin::{failure, kind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

pub(crate) mod renewal;

/// What `view` asked of the client is put with what the terminal's other
/// views asked: one ask of each view, its last (so a view that asks over
/// and over takes no more room than one that asks once).
fn asked_by(asked: &mut Vec<(String, String)>, view: &str, what: String) {
    asked.retain(|(asker, _)| asker != view);
    asked.push((view.to_string(), what));
}

/// A file the user named to a view, read for it: a plain file, at most
/// `term::MAX_FILE` bytes. `~/` is the user's home.
fn read_user_file(path: &str) -> Result<Vec<u8>> {
    let path = match path.strip_prefix("~/") {
        Some(rest) => {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
        }
        None => std::path::PathBuf::from(path),
    };
    let meta = std::fs::metadata(&path).map_err(|e| anyhow!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(anyhow!("{} is not a file", path.display()));
    }
    if meta.len() as usize > term::MAX_FILE {
        return Err(anyhow!(
            "{} is larger than {} bytes",
            path.display(),
            term::MAX_FILE
        ));
    }
    Ok(std::fs::read(&path)?)
}

/// A decoded argument as a person reads it: text as it is; a record of
/// one member as that member (an amount is `{value}`); another record as
/// its members, `name=value`.
fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Object(members) if members.len() == 1 => {
            plain(members.values().next().unwrap())
        }
        serde_json::Value::Object(members) => members
            .iter()
            .map(|(name, value)| format!("{name}={}", plain(value)))
            .collect::<Vec<_>>()
            .join(" "),
        other => other.to_string(),
    }
}

/// Each action as `service.method` and its arguments by name, decoded by
/// the service's schema (asked of the node). Long values are cut.
async fn describe_actions(node: &Node, actions: &[psibase::Action]) -> Vec<String> {
    let mut schemas: psibase::SchemaMap = HashMap::new();
    for action in actions {
        if !schemas.contains_key(&action.service) {
            if let Ok(schema) = node.schema(action.service).await {
                schemas.insert(action.service, std::sync::Arc::new(schema));
            }
        }
    }
    let handlers = psibase::schema_handlers();
    let mut lines = Vec::new();
    for action in actions {
        match psibase::action_data_to_json(
            &schemas,
            &handlers,
            action.service,
            action.method,
            &action.rawData,
        ) {
            Some((name, json)) => {
                lines.push(format!("  {}.{name}", action.service));
                match serde_json::from_str::<serde_json::Value>(&json) {
                    Ok(serde_json::Value::Object(members)) => {
                        for (key, value) in members {
                            let text = plain(&value);
                            let shown: String = text.chars().take(60).collect();
                            let more = if text.chars().count() > 60 {
                                format!("… ({} characters)", text.chars().count())
                            } else {
                                String::new()
                            };
                            lines.push(format!("      {key}: {shown}{more}"));
                        }
                    }
                    _ => lines.push(format!(
                        "      {}",
                        json.chars().take(70).collect::<String>()
                    )),
                }
            }
            None => lines.push(format!(
                "  {}.{}  ({} bytes of arguments, which the service's schema does not describe)",
                action.service,
                action.method,
                action.rawData.len()
            )),
        }
    }
    lines
}

/// Holds the lock of a tables file until dropped: one writer at a time
/// among the programs of this user on this machine.
fn lock_file(tables: &std::path::Path) -> Result<std::fs::File> {
    if let Some(dir) = tables.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(tables.with_extension("lock"))?;
    file.lock()?;
    Ok(file)
}

/// THE CLIENT'S RULE for a transaction. The node trial-runs a transaction
/// against its last head, always (trials run in parallel; that does not
/// change), and that head can be older than the block this client's own
/// state is of. So a push says the block the client is at (`after`: see
/// `Driver::push_after`) and the NODE holds the transaction, untried,
/// until its head is there (gofractally/psibase#2368). A refusal is then
/// a refusal: it is reported, in the service's words, and NOTHING is sent
/// a second time. A node that did not get to that block in its own time
/// answers "not tried" (409): that is reported in the node's words, as
/// something that did not happen, and is not sent again either.
/// (Before the node could hold a transaction this host pushed a refused
/// one twice more, a block apart, blindly.)
///
/// ONE EXCEPTION: "not tried" FOR WANT OF AN ACCOUNT'S SESSION (401:
/// [`crate::node::PushAnswer::NoSession`]). The node did not take the token
/// the push went with, and that is the sign-in's matter, not the
/// transaction's: the sign-in is renewed as for a read the node refused
/// for it, and THE SAME BYTES are pushed once more ([`renewal`],
/// [`Signed`]). NOTHING IS SIGNED AGAIN: a signature does not depend on
/// the token. And nothing can be applied twice by it: the first answer was
/// the node's own word that it looked at nothing (and an account's
/// sequence is used once besides). Where the transaction's own time is
/// over by then, the node refuses it and the plugin is told that, in the
/// node's words: nothing is signed anew without the person.
const NOT_TRIED: &str = "the node did not try the transaction, so nothing was applied";

/// What a plugin is told of a transaction that ended in the sign-in
/// ([`renewal`]), after the sentence a read has there: the first thing a
/// person asks of a transaction is whether it was applied.
const NOT_TRIED_FOR_THE_SIGN_IN: &str = "the transaction was not tried, so nothing was applied";

/// What a plugin is told, after the kind `key-replaced`, where the network
/// does not take this client's key for the account any more: a transaction
/// the account's auth service refused for it ([`outcome_of`]), and a
/// sign-in the node refused when the host renewed it ([`renewal`]).
const KEY_WAS_REPLACED: &str = "this account's key was replaced; sign in again";

/// What the resource service says when the account that pays has no fuel.
// (Its words, inside Transact's run of the transaction: they are the refusal's text only while a callee's text is passed up, the open decision of doc/consensus/host-api.md 15.6.)
const OUT_OF_FUEL: &str = "insufficient resource balance";

/// That, as a sentence: whose fuel, from the service's own words.
fn out_of_fuel(error: &str) -> String {
    let who = error
        .split(OUT_OF_FUEL)
        .next()
        .and_then(|before| before.trim_end().strip_suffix(" has"))
        .and_then(|before| {
            before
                .rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.'))
                .next()
        })
        .filter(|who| !who.is_empty())
        .unwrap_or("the account");
    format!("{who} is out of fuel: the network bills every transaction, and nothing is left to pay for this one")
}

/// NO LIMIT OF THE CALLER'S, for [`Driver::step`] and what steps on it:
/// the step ends when something came, or at a time somebody set (a
/// deadline of the broker's, a wake a view or a screen asked for, the
/// module check), and for nothing else. A loop somebody sits at waits
/// like this: it has no clock of its own, and does not turn while
/// nothing happens.
pub const NO_LIMIT: Duration = Duration::MAX;

/// What one burst of turns says of itself ([`Driver::burst`]). Nothing
/// of it is kept here: each burst says both anew. (A terminal whose
/// turn carries bursts of its own keeps, for the loop that steps for
/// it, whether one of them carried anything: `tui::App::carried`.)
pub(crate) struct Burst {
    /// It carried something: the broker had something for its first
    /// pass, or its first turn moved.
    pub(crate) carried: bool,
    /// Its last turn still moved: work is left.
    pub(crate) left: bool,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What comes back to the loop from outside it.
pub enum Msg {
    Socket(events::Event),
    /// A host call's answer from the network.
    Done {
        id: u64,
        result: Result<Vec<u8>>,
    },
    /// What the Accounts service said of the stored spellings a plugin's
    /// `account_names` or `account_of` waits for ([`Naming`]): one entry
    /// for each number asked, none where no row is stored.
    Names {
        id: u64,
        said: Result<Vec<Option<String>>>,
    },
    /// The head a signing asked the node for ([`Driver::ask_head`]): what
    /// the transaction that waits for it is signed against; and, asked
    /// after it, what the key's claim takes its checker from: the keys the
    /// account's record holds and the network's key checkers. Both, or the
    /// first that failed. And, where the transaction carries evidence, the
    /// code the accounts its evidence names hold now, asked last.
    SigningHead {
        id: u64,
        result: Result<(
            psibase::SigningHead,
            crate::checker::ForClaim,
            crate::checker::EvidenceCode,
        )>,
    },
    /// A transaction's actions with their arguments decoded, for the
    /// question that is asked before it is signed.
    Described {
        id: u64,
        app: String,
        lines: Vec<String>,
    },
    /// A subscription whose answer was of a block below the floor (the
    /// block of the session's own last applied transaction, or
    /// `--at-least-block`: [`Driver::floor`]) is asked for again now
    /// ([`ASK_AGAIN`]).
    Subscribe(events::Command),
    /// A plugin's call that waited to learn how its service takes a
    /// query ([`crate::pql`]): the request for the service's door has its
    /// answer, with the token it went with ([`Driver::door_answered`]).
    /// ANSWERED, THE CALL GOES ON WITH IT, ONCE: a node that refused the
    /// question with no sign has said nothing of the door, so nothing of
    /// it is kept, and it is the plugin's next call that asks again.
    Door {
        call: HostCall,
        carried: Option<String>,
        result: Result<crate::pql::Door>,
    },
    /// The modules that are no longer what their app has: (service, file).
    Modules(Vec<(String, String)>),
    /// A pushed transaction has the node's answer: the transaction as it
    /// was signed, the token its request went with, and what the node
    /// answered, as the node client said it ([`Driver::push_answered`]).
    Pushed {
        signed: Signed,
        carried: Option<String>,
        answer: Result<crate::node::PushAnswer>,
    },
    /// Whether the node still takes this client's key for the signed-in
    /// account (asked once, when a session with an unlocked key starts).
    KeyChecked(bool),
    /// A plugin's read of its own service has its answer (`query`, `read`,
    /// `read_at`): the call, the token its request went with, and the
    /// answer as the plugin is to have it, or why there is none as the
    /// node client said it ([`Driver::read_answered`]).
    Read {
        call: HostCall,
        carried: Option<String>,
        result: Result<Vec<u8>>,
    },
    /// What became of the sign-in a quiet renewal made, and that sign-in's
    /// number at the token's holder ([`Driver::renewed`]).
    Renewed(u64, renewal::Renewed),
    /// The verify services an app's plugin may name in evidence, as the
    /// chain says (or why that could not be read).
    Verifiers {
        app: String,
        list: Result<Vec<AccountNumber>>,
    },
    /// Who bills on this network, as the chain says ([`who_bills_of`]): an
    /// account, nobody, or why that could not be read.
    WhoBills(Result<Option<AccountNumber>>),
    /// A transfer being finished on another network ([`crate::across`]).
    Across(crate::across::Event),
    /// The moment a view asked to be woken at ([`Driver::wake`]): the
    /// terminal, the view's app, and which of its wakes this was.
    Wake {
        seat: SeatId,
        app: String,
        turn: u64,
    },
    /// The timer of a plugin's wake came ([`Driver::set_wake`], `wake_at`):
    /// the app, and which of its wakes this was.
    PluginWake {
        app: String,
        turn: u64,
    },
    /// WHAT A BROWSER DELIVERED TO THE LISTENER OF A TERMINAL'S SIGN-IN
    /// SCREEN, and the number of the hand-off it listened for. It comes
    /// from the listener's thread ([`Driver::hand_over`]): the loop, which
    /// waits on this channel, is woken by the delivery itself.
    HandedOver {
        seat: SeatId,
        handoff: u64,
        delivery: crate::handoff::Delivery,
    },
}

/// THE WAKE OF THE CLIENT'S OWN SIGN-IN SCREEN on a terminal is kept under
/// this name ([`Driver::wake`]). No app has it (an account's name has no
/// space), and no view is told of it: as with the home screen's (the empty
/// name), the driver's step ends when it is due, and the terminal looks at
/// its screen.
pub const SIGN_IN_WAKE: &str = "sign in";

/// A plugin's `account_names` or `account_of` that waits for the node: the
/// one request it made, and what its answer is made of when the node's
/// comes ([`Msg::Names`]).
pub(crate) struct Naming {
    /// The app whose plugin asked, as the broker says: the part of the
    /// names ([`names::Directory`]) that is read and that the answer is
    /// kept in. Never another app's.
    pub(crate) app: String,
    /// The numbers the node is asked for, in one request.
    pub(crate) numbers: Vec<u64>,
    /// The block the read is made at or after ([`Driver::floor`]).
    pub(crate) at_least: u32,
    what: NamingOf,
    /// The plugin's call as it was made, and the token the request went
    /// with: where the node says that the sign-in is not taken, the
    /// sign-in is renewed and THE CALL IS MADE AGAIN, as a plugin's read
    /// of its own service is ([`Driver::read_answered`]).
    call: HostCall,
    carried: Option<String>,
}

enum NamingOf {
    /// `account_names`: what was asked and what was known already.
    Names(names::Asked),
    /// `account_of`: the spelling a person typed.
    Spelling(String),
}

/// What the Accounts service answered to [`names::names_query`], read:
/// `{"data":{"accountNames":[...]}}`, an entry a spelling or null. Whatever
/// else an entry is (a node that answers a number, a list) is read as no
/// spelling. An answer that has no such list is a failure: nothing was read.
fn names_said(body: &[u8]) -> Result<Vec<Option<String>>> {
    let unreadable = |why: &str| {
        anyhow!(
            "{}",
            failure(kind::HOST, format!("the names could not be read: {why}"))
        )
    };
    let answer: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| unreadable("the answer is no JSON"))?;
    match answer.pointer("/data/accountNames") {
        Some(serde_json::Value::Array(entries)) => Ok(entries
            .iter()
            .map(|entry| entry.as_str().map(str::to_string))
            .collect()),
        _ => Err(unreadable(match answer.pointer("/errors/0/message") {
            Some(serde_json::Value::String(said)) => said,
            _ => "the answer has no accountNames",
        })),
    }
}

/// WHAT A CLIENT PLUGIN'S `key_checkers` IS ANSWERED, of what the one
/// request for the node's list handed ([`Node::checkers_asked`]): THE BYTES
/// AS THE NODE GAVE THEM, packed as `read_file`'s are and not read here (a
/// body that is no list goes to the plugin unchanged, and no bytes are an
/// answer: the empty list is the node's to say); or, where there is no
/// list, the failure of the call, of the kind `host` (the host could not
/// get what was asked), in the words every host says
/// ([`crate::checkers::NoList::to_a_plugin`]). Nothing ever stands in for a
/// list that could not be had.
fn key_checkers_answer(
    reply: std::result::Result<Vec<u8>, crate::checkers::NoList>,
) -> Result<Vec<u8>> {
    reply
        .map(|list| psio::to_pssz(&list))
        .map_err(|none| anyhow!("{}", failure(kind::HOST, none.to_a_plugin())))
}

/// An installed package, as the chain's `packages` service records it
/// (`InstalledPackage`): who installed it (the sender of `postinstall`,
/// which lists only accounts that sender controls), every account it
/// NAMES, and the accounts it installs AS SERVICES.
///
/// ACCOUNTS ARE HELD BY NUMBER, here and in everything below. The chain
/// gives an account as the text of its number, which for a hashed account
/// (`#...`) is not what a person typed for it, nor what a plugin names;
/// the three are one account and one number ([`account_said`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub owner: AccountNumber,
    pub accounts: Vec<AccountNumber>,
    pub services: Vec<AccountNumber>,
}

/// The account a text names, where the text is the chain's (a query's
/// answer: the text of a number, or a name) or an app's name: its number.
/// None: no account's text, and the empty text (the null account).
pub fn account_said(text: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(text)
        .ok()
        .filter(|account| account.value != 0)
}

/// Whether `account` is one of the chain's key verifiers ([`host::KEY_VERIFIERS`]).
fn key_verifier(account: AccountNumber) -> bool {
    host::KEY_VERIFIERS.contains(&account)
}

/// The most services of an app's package(s) whose owners are read for
/// [`allowed_verifiers`]. A package installs a handful. More than this is
/// NOT cut down: the list is then not made at all, and every evidence of
/// that app is refused with the reason ([`too_many_services`]).
pub const MAX_PACKAGE_SERVICES: usize = 64;

/// The accounts that could be `app`'s verify services, before their own
/// owners are looked at: THE SERVICES OF A PACKAGE THAT INSTALLS `app`'S
/// OWN SERVICE. That is every account an installed package lists among
/// its `services` (and its `accounts`), where the same package lists `app`
/// among its `services` and its recorded owner is `app`'s owner. Without
/// `app` itself and the chain's key verifiers; sorted.
///
/// NEVER A SUB-ACCOUNT (`name+N`), whatever a package lists: the one
/// sub-account an app's plugin names is the app's own validator, by what
/// the chain says of its code and not by a package's word
/// ([`allowed_verifiers`]); another app's validator is no app's to name,
/// though one package installed both.
///
/// A PACKAGE THAT ONLY NAMES ACCOUNTS NEVER COUNTS (gofractally/psibase#2461).
/// `ReservedNames` lists a thousand accounts, the app and every other
/// app's verifier among them, and installs none of them as a service: read
/// as "the package that installed the app", it would make every account in
/// it one package with every other, and the rule would mean nothing.
pub fn package_services(
    app: AccountNumber,
    owner: Option<AccountNumber>,
    packages: &[Installed],
) -> Vec<AccountNumber> {
    let mut services = Vec::new();
    if let Some(owner) = owner {
        for package in packages {
            let lists = |account: AccountNumber| {
                package.services.contains(&account) && package.accounts.contains(&account)
            };
            if package.owner == owner && lists(app) {
                services.extend(
                    package
                        .services
                        .iter()
                        .copied()
                        .filter(|service| *service != app && lists(*service))
                        .filter(|service| !service.is_subaccount()),
                );
            }
        }
    }
    services.retain(|service| !key_verifier(*service));
    services.sort();
    services.dedup();
    services
}

/// Why no list is made for `app`, if its package(s) install more services
/// than a host reads the owners of: nothing is dropped silently.
pub fn too_many_services(app: &str, services: &[AccountNumber]) -> Option<String> {
    (services.len() > MAX_PACKAGE_SERVICES).then(|| {
        format!(
            "the package of {app} installs {} services beside it, more than the {MAX_PACKAGE_SERVICES} a client reads: no verify service is taken to be {app}'s",
            services.len()
        )
    })
}

/// What the chain says NOW of an app's own validator ([`own_validator`]).
/// Read from the chain ([`verifiers_asked`]); nothing of it comes from the
/// plugin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValidatorNow {
    /// There is such an account (`accounts`' `getAccount`).
    pub exists: bool,
    /// It holds code the chain runs to check a proof: its code row is
    /// there, with a hash that is not that of a row without code, and of
    /// `vmType` 0 (`setcode`'s `code(account)`, by the one test every
    /// account evidence names is put to: [`crate::checker::code_hash`]).
    ///
    /// NO FLAG is asked (gofractally/psibase#3275): the flag `isVerify`
    /// says "one of the chain's own verify services", which an app's
    /// validator is not, and the node reads none for a transaction's claim.
    pub has_code: bool,
}

/// `app`'s own VALIDATOR: its sub-account 255
/// (`psibase::app_folder::VALIDATOR_SUB`), the account an app folder's
/// validator is the code of (`"+255"` in its `psibase.json`). None for an account that is
/// itself a sub-account: that is no app, and "its" 255 is its primary's.
pub fn own_validator(app: AccountNumber) -> Option<AccountNumber> {
    use psibase::app_folder::{code_account, VALIDATOR_SUB};
    (app.value != 0 && !app.is_subaccount()).then(|| code_account(app, VALIDATOR_SUB))
}

/// The verify services `app`'s plugin may name in evidence. The rule:
/// `app` itself; and a service that an installed package installs together
/// with `app`'s own service under `app`'s owner ([`package_services`]) AND whose owner
/// NOW, as the chain's `auth-delg` says (`owners`: account and owner, for
/// the accounts that have one AND whose auth service is `auth-delg` now:
/// [`owners_in_control`]), is `app`'s owner. `app`'s own owner is one in
/// that sense too.
///
/// Why both: `packages.postinstall` records what its sender says under the
/// sender's own name (and refuses accounts the sender does not control),
/// so only the app's owner speaks for the app; but a package's row is of
/// the time it was installed, and an account can change owner later. An
/// account with no owner on `auth-delg` is not allowed (except `app`
/// itself). The chain's key verifiers are never among them.
///
/// AND `app`'S OWN VALIDATOR (gofractally/psibase#2954): its sub-account
/// 255 ([`own_validator`]), where the chain says now that the account
/// exists and that it holds code the chain runs (`validator`:
/// [`ValidatorNow`]). It needs no owner and no package (an app folder's
/// deploy records none), because the chain itself ties that account to the
/// app: only the primary account makes its sub-account
/// (`accounts.preapproveAcc`, `newAccount`), and a sub-account's code is
/// authorised only by itself or its primary (`setcode.authCode`). It needs
/// NO FLAG either: the flag `isVerify` is the mark of the chain's own
/// verify services, and no host asks it for evidence. No other
/// sub-account is ever on a list: not another number of the app's, and
/// not what a package lists ([`package_services`]).
///
/// What this list bounds is WHICH ACCOUNT a plugin may name. That the code
/// the named account holds is not a key checker's is looked at by its hash,
/// at every signing ([`crate::checker::ForClaim::evidence_checker`]).
pub fn allowed_verifiers(
    app: AccountNumber,
    owner: Option<AccountNumber>,
    packages: &[Installed],
    owners: &[(AccountNumber, AccountNumber)],
    validator: ValidatorNow,
) -> Vec<AccountNumber> {
    let mut allowed = vec![app];
    if let Some(owner) = owner {
        let services = package_services(app, Some(owner), packages);
        allowed.extend(
            services
                .into_iter()
                .filter(|service| owners.iter().any(|(a, o)| a == service && *o == owner)),
        );
    }
    if validator.exists && validator.has_code {
        allowed.extend(own_validator(app));
    }
    allowed.retain(|account| !key_verifier(*account));
    allowed.sort();
    allowed.dedup();
    allowed
}

/// The auth service under which an account's row on `auth-delg` means
/// something: only then does the owner named there control the account.
pub const OWNED_UNDER: &str = "auth-delg";

/// The owner rows that prove control: those of accounts whose AUTH
/// SERVICE, as the `accounts` service says now (`auth`: account and its
/// auth service), is `auth-delg`. `auth-delg` answers `owner(account)`
/// from its table whether or not the account still uses it, and anybody
/// may write their own row there: an account that was moved to another
/// auth service (`auth-sig`, say) keeps its old row, and that row says
/// nothing of who controls the account. An account whose auth service is
/// anything else, or could not be read, has no owner here.
pub fn owners_in_control(
    owners: &[(AccountNumber, AccountNumber)],
    auth: &[(AccountNumber, AccountNumber)],
) -> Vec<(AccountNumber, AccountNumber)> {
    let owned_under = account_said(OWNED_UNDER);
    owners
        .iter()
        .filter(|(account, _)| {
            auth.iter()
                .any(|(a, service)| a == account && Some(*service) == owned_under)
        })
        .copied()
        .collect()
}

/// Where the chain says who bills, and what it is asked there: the host of
/// `transact`, whose query service answers the field `billingService` of
/// its query root.
const WHO_BILLS_AT: &str = "transact";
const WHO_BILLS_ASKED: &str = "query { billingService }";

/// WHO BILLS ON THIS NETWORK, AS THE CHAIN SAYS IT NOW: the account that
/// `transact`'s one row for the billing service names (its action
/// `setBillingService` alone writes that row). ONE read of that service's
/// query side, made as the signed-in user and as every read of this
/// host's own is ([`Node::query`]): where the service publishes a pql
/// schema the text is compiled here and posted to its `/pql`; where it
/// publishes none the text is posted to its `/graphql`. Nothing of the
/// answer comes from a plugin, and nothing of it is kept here: the broker
/// keeps what it is told ([`Broker::who_bills_said`]).
///
/// `Some(account)`: the chain names it. `None`: the chain names nobody (no
/// row, or the account with no name). An error: it could not be read (the
/// node gave no answer or refused, or [`who_bills_in`] says why).
async fn who_bills_of(node: &Node) -> Result<Option<AccountNumber>> {
    let asked = WHO_BILLS_ASKED.as_bytes().to_vec();
    let answer = node.query(WHO_BILLS_AT, host::GRAPHQL, asked).await?;
    who_bills_in(&answer)
}

/// What an answer to [`WHO_BILLS_ASKED`] says. NOT READ IS NOT "NOBODY":
/// only the field itself, answered as nothing or as the empty name, says
/// that nobody bills. An answer with errors, one without the field, a
/// value that is no text, and text that is no account's name are each an
/// error: nothing is kept of it, and the chain is asked again at the next
/// transaction.
fn who_bills_in(answer: &[u8]) -> Result<Option<AccountNumber>> {
    let answer: serde_json::Value = serde_json::from_slice(answer)?;
    if let Some(errors) = answer.get("errors").filter(|e| !e.is_null()) {
        return Err(anyhow!("{WHO_BILLS_AT} refused the query: {errors}"));
    }
    let data = answer.get("data");
    match data.and_then(|data| data.get("billingService")) {
        Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(name)) if name.is_empty() => Ok(None),
        Some(serde_json::Value::String(name)) => account_said(name)
            .map(Some)
            .ok_or_else(|| anyhow!("{name:?} is not an account's name")),
        _ => Err(anyhow!("the answer does not say who bills")),
    }
}

/// Reads what [`allowed_verifiers`] needs from the chain: the app's owner
/// (`auth-delg`'s `owner(account)`), the installed packages (`packages`'
/// `installed`, page by page; the table is keyed by name and owner, not by
/// account, so the pages are read until a package of its owner's is found
/// that installs the app's own service, within a bound), and then the
/// owner, now, of each service of that package (one request; more than
/// [`MAX_PACKAGE_SERVICES`] of them is a refusal, not a cut). And what the
/// chain says of the app's own validator ([`ValidatorNow`]): whether there
/// is such an account (`accounts`' `getAccount`, the row of that account)
/// and, where there is, its code row (`setcode`'s `code(account)`, the row
/// of that account's number). Each is a row by its key; nothing is listed.
async fn verifiers_of(node: &Node, app: &str) -> Result<Vec<AccountNumber>> {
    let ask = |service: &'static str, query: String| {
        let node = node.clone();
        async move {
            let bytes = node
                .query(service, host::GRAPHQL, query.into_bytes())
                .await?;
            let answer: serde_json::Value = serde_json::from_slice(&bytes)?;
            if let Some(errors) = answer.get("errors").filter(|e| !e.is_null()) {
                return Err(anyhow!("{service} refused the query: {errors}"));
            }
            Ok(answer["data"].clone())
        }
    };
    verifiers_asked(ask, app).await
}

/// [`verifiers_of`], with the chain asked through `ask` (a service and a
/// GraphQL query; the answer's `data`).
///
/// `app` is the app's NAME, as its address has it. Its number is what the
/// chain is asked about and what the chain's answers are compared with:
/// an account is written into a query as the text of its number, which
/// every one of these queries takes, and which has no character a GraphQL
/// string must escape.
async fn verifiers_asked<Ask, Answer>(ask: Ask, app: &str) -> Result<Vec<AccountNumber>>
where
    Ask: Fn(&'static str, String) -> Answer,
    Answer: std::future::Future<Output = Result<serde_json::Value>>,
{
    let name = app;
    let app = account_said(name).ok_or_else(|| anyhow!("{name:?} is not an account's name"))?;
    let owner = ask(
        "auth-delg",
        format!(r#"query {{ owner(account: "{app}") {{ owner }} }}"#),
    )
    .await?;
    let owner = owner["owner"]["owner"].as_str().and_then(account_said);
    // The app's own row counts only while `auth-delg` IS its auth service
    // (see `owners_in_control`): otherwise the app has no owner here and
    // names no verify service but itself.
    let owner = match owner {
        Some(owner) => {
            let account = ask(
                "accounts",
                format!(r#"query {{ getAccount(accountName: "{app}") {{ authService }} }}"#),
            )
            .await?;
            let service = account["getAccount"]["authService"]
                .as_str()
                .and_then(account_said);
            let auth: Vec<_> = service.map(|service| (app, service)).into_iter().collect();
            owners_in_control(&[(app, owner)], &auth)
                .pop()
                .map(|(_, owner)| owner)
        }
        None => None,
    };
    let mut packages: Vec<Installed> = Vec::new();
    let mut after = String::new();
    // At most this many pages of a hundred: a chain with more installed
    // packages than that lists an app's package among the first, or the
    // app names no verify service but itself.
    for _ in 0..20 {
        let Some(owner) = owner else {
            break;
        };
        let query = format!(
            r#"query {{ installed(first: 100{}) {{ edges {{ node {{ owner accounts services }} }} pageInfo {{ hasNextPage endCursor }} }} }}"#,
            if after.is_empty() {
                String::new()
            } else {
                format!(r#", after: "{after}""#)
            }
        );
        let page = ask("packages", query).await?;
        let installed = &page["installed"];
        for edge in installed["edges"].as_array().into_iter().flatten() {
            let node = &edge["node"];
            let accounts = |field: &str| {
                node[field]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str().and_then(account_said))
                    .collect::<Vec<AccountNumber>>()
            };
            // (A package whose owner is no account's text is nobody's: it is not read.)
            if let Some(owner) = node["owner"].as_str().and_then(account_said) {
                packages.push(Installed {
                    owner,
                    accounts: accounts("accounts"),
                    services: accounts("services"),
                });
            }
        }
        // (Found: a package of its owner's that INSTALLS the app's service. One that only names the app is read past.)
        let found = packages
            .iter()
            .any(|p| p.owner == owner && p.services.contains(&app) && p.accounts.contains(&app));
        if found
            || !installed["pageInfo"]["hasNextPage"]
                .as_bool()
                .unwrap_or(false)
        {
            break;
        }
        after = installed["pageInfo"]["endCursor"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if after.is_empty() {
            break;
        }
    }
    // Who owns each of those accounts NOW: one request, a field for each.
    let accounts = package_services(app, owner, &packages);
    // More than a client reads: no list, and the words say why. Nothing is cut.
    if let Some(why) = too_many_services(name, &accounts) {
        return Err(anyhow!("{why}"));
    }
    let mut owners = Vec::new();
    if !accounts.is_empty() {
        let fields: Vec<String> = accounts
            .iter()
            .enumerate()
            .map(|(n, account)| format!(r#"a{n}: owner(account: "{account}") {{ owner }}"#))
            .collect();
        let answer = ask("auth-delg", format!("query {{ {} }}", fields.join(" "))).await?;
        for (n, account) in accounts.iter().enumerate() {
            if let Some(now) = answer[format!("a{n}")]["owner"]
                .as_str()
                .and_then(account_said)
            {
                owners.push((*account, now));
            }
        }
    }
    // And which auth service each of them has NOW: one request more, a
    // field for each (the same accounts, the same bound). A row on
    // `auth-delg` of an account that no longer uses it is not an owner.
    let mut auth = Vec::new();
    if !owners.is_empty() {
        let fields: Vec<String> = accounts
            .iter()
            .enumerate()
            .map(|(n, account)| {
                format!(r#"a{n}: getAccount(accountName: "{account}") {{ authService }}"#)
            })
            .collect();
        let answer = ask("accounts", format!("query {{ {} }}", fields.join(" "))).await?;
        for (n, account) in accounts.iter().enumerate() {
            if let Some(service) = answer[format!("a{n}")]["authService"]
                .as_str()
                .and_then(account_said)
            {
                auth.push((*account, service));
            }
        }
    }
    // The app's own validator, as the chain says NOW. Its code row is
    // asked for only where there is such an account: `setcode` keeps a
    // row for any number its `setFlags` was given.
    let mut validator = ValidatorNow::default();
    if let Some(account) = own_validator(app) {
        let row = ask(
            "accounts",
            format!(r#"query {{ getAccount(accountName: "{account}") {{ authService }} }}"#),
        )
        .await?;
        validator.exists = row["getAccount"].is_object();
        if validator.exists {
            let row = ask(
                "setcode",
                format!(r#"query {{ code(account: "{account}") {{ codeHash vmType }} }}"#),
            )
            .await?;
            validator.has_code = crate::checker::code_hash(&row["code"]).is_ok();
        }
    }
    Ok(allowed_verifiers(
        app,
        owner,
        &packages,
        &owners_in_control(&owners, &auth),
        validator,
    ))
}

/// Where a session's own last applied transaction is: the block the
/// node's reply to its push named (`PushReply::block`), which was
/// published when the reply was sent. No read of this session is answered
/// below it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastApplied {
    pub block: psibase_client_plugin::stamp::Stamp,
}

/// What became of a push, as the plugin that submitted is told: the
/// packed receipt, or the failure with its kind; and, where it was
/// applied, the block it is in. `refused_key`: what `transact`
/// says when the sender's auth service refuses the claim.
///
/// The push waits for `block` (node.rs `PUSH_LEVEL`). Applied is ONLY
/// `outcome: ok` with a block named: a reply that says less (a trial that
/// passed) is not a receipt. This host pushes a transaction ONCE.
/// What a person reads when the account's sequence was used by a
/// transaction signed somewhere else (gofractally/psibase#2512).
pub(crate) const SIGNED_ELSEWHERE: &str =
    "another transaction of this account was signed elsewhere a moment ago: try again";

/// The account's last sequence, where a push was refused in the words of
/// Accounts (`transaction sequence S is not above the last of <account>,
/// L: ...`): `Some(L)`. `Some(0)` for the other refusals of a sequence,
/// which do not name it; `None` if the push was not refused for its
/// sequence.
fn sequence_refusal_of(pushed: &Result<crate::node::PushAnswer>) -> Option<u32> {
    let words = match pushed {
        Err(error) => format!("{error:#}"),
        Ok(crate::node::PushAnswer::NotTried(words))
        | Ok(crate::node::PushAnswer::NoSession(words)) => words.clone(),
        // (Accounts' words, inside Transact's own run of the transaction:
        // they are the refusal's text only while a callee's text is passed
        // up, the open decision of doc/consensus/host-api.md 15.6.)
        Ok(crate::node::PushAnswer::Refused(refusal)) => refusal.text.clone(),
        Ok(crate::node::PushAnswer::Answered(reply)) if reply.outcome != "ok" => {
            reply.error.clone().unwrap_or_default()
        }
        Ok(_) => return None,
    };
    psibase::refused_sequence_last(&words)
}

/// WHOSE ANSWERS THE SUBMITTING PLUGIN IS HANDED when its transaction is
/// applied (gofractally/psibase#3303; `Applied::answers` is the rule): how
/// many actions the transaction was pushed with, and the positions among
/// them of the actions that plugin itself added, in the order it added
/// them. The positions are THE BROKER'S WORD (`Submit::own`), by its
/// record of which module sent each action, and the only thing this host
/// goes by: not an action's service, not how many lead for fuel. This host
/// adds no action of its own to a transaction (the key's claim is not
/// one); what leads for fuel is the broker's, and is in none of the
/// positions.
///
/// `own` none: the broker did not say, and the plugin is handed no answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OwnActions {
    pub actions: usize,
    pub own: Option<Vec<u32>>,
}

impl OwnActions {
    /// What those actions answered, by the node's reply to the push
    /// ([`crate::node::PushReply::answers`]): all of them or none.
    fn answers(&self, reply: &crate::node::PushReply) -> Option<Vec<Vec<u8>>> {
        reply.answers(self.actions, self.own.as_deref()?)
    }

    /// ONE LINE FOR WHOEVER DEVELOPS about an applied transaction (the
    /// log, `$PSICL_LOG`): how many actions were pushed, which of them the
    /// broker said are the submitting plugin's own, and what that plugin
    /// is handed, `answers`: how many answers and how many bytes each is;
    /// or none, and then the form of the node's reply that none could be
    /// read from ([`crate::node::PushReply::form`]). NO VALUE OF ANY ANSWER
    /// is in it: an answer is a service's to the plugin that called it,
    /// and a log is read by others.
    fn said(&self, reply: &crate::node::PushReply, answers: &Option<Vec<Vec<u8>>>) -> String {
        let own = match &self.own {
            Some(own) => format!("{own:?}"),
            None => "not said by the broker".to_string(),
        };
        let handed = match answers {
            Some(answers) => format!(
                "{}, of {:?} bytes",
                answers.len(),
                answers.iter().map(Vec::len).collect::<Vec<_>>()
            ),
            None => format!("none (the node's reply: {})", reply.form()),
        };
        format!(
            "Actions pushed: {}; the submitting plugin's own: {own}; answers handed to it: {handed}",
            self.actions
        )
    }
}

/// A TRANSACTION AS IT WAS SIGNED ([`Driver::push`]): the bytes that are
/// pushed, where to, and what is needed to tell its plugin what became of
/// it. It is kept whole while the push is at the node, so that where the
/// node did not try it for want of a session THE SAME BYTES are pushed
/// once more ([`renewal`]). Nothing is signed from it: no key is near it.
pub struct Signed {
    /// The broker's number of the plugin's call it answers.
    id: u64,
    /// The terminal it was signed for, where there is one: whose bar marks
    /// that it was sent ([`Terminal::sent`]).
    seat: Option<SeatId>,
    /// The signed transaction, packed: what is pushed, byte for byte.
    bytes: Vec<u8>,
    /// The block it is to be tried at or after ([`Driver::push_after`]),
    /// as it was when the transaction was signed.
    after: Option<u32>,
    /// Its id, the 32 bytes: what the plugin's receipt holds
    /// (`host::Applied::id`). The developer's log writes them in hex
    /// ([`hex_of`]).
    txid: [u8; 32],
    /// What `transact` says when the sender's auth service refuses the claim.
    refused_key: String,
    /// Whose answers the plugin is handed when the node has applied it.
    whose: OwnActions,
    /// The account its sequence is of.
    first: Option<AccountNumber>,
}

/// A transaction's id as a person and a log read it: small hex letters.
fn hex_of(id: &[u8; 32]) -> String {
    id.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// THE BROKER'S RECORD OF A TRANSACTION, out of the body of its host call
/// (`psibase_broker::broker::SUBMIT`): one packed `SubmitCall`, READ
/// STRICTLY, as the broker reads what a host gives it. It reads as the
/// record, and the record packs again to the very same bytes. So a
/// transaction has one form here and everything a host decides by is in
/// what was read: bytes of another record, or a record with a member this
/// code does not know, are no transaction, and why is said.
pub(crate) fn submit_said(body: &[u8]) -> std::result::Result<SubmitCall, String> {
    let said: SubmitCall = psio::from_pssz(body).map_err(|why| why.to_string())?;
    if psio::to_pssz(&said) != body {
        return Err("the bytes are not the ones a transaction's record packs to".to_string());
    }
    Ok(said)
}

/// How a joined service's plugin said the user allowed its actions, as a
/// log line says it: the library's word for the number (`once`,
/// `standing`); the number itself where it is no way this code knows.
fn how_said(how: u8) -> String {
    host::Allowed::from_wire(how).map_or_else(|| how.to_string(), |how| how.word().to_string())
}

/// THE ACTIONS A TRANSACTION IS SIGNED WITH, out of the broker's record of
/// it: each in its place, sent by `sender`. The service is the broker's
/// word (the app of the plugin that added the action, by the number kept
/// for it) and the method is the plugin's own number. BOTH ARE MOVED into
/// what is signed, the eight bytes each as they came: no name is turned on
/// the way.
pub(crate) fn actions_to_sign(
    sender: AccountNumber,
    actions: Vec<TxAction>,
) -> Vec<psibase::Action> {
    actions
        .into_iter()
        .map(|action| psibase::Action {
            sender,
            service: action.service,
            method: action.method,
            rawData: action.data.into(),
        })
        .collect()
}

fn outcome_of(
    pushed: Result<crate::node::PushAnswer>,
    id: [u8; 32],
    refused_key: &str,
    whose: &OwnActions,
) -> (Result<Vec<u8>>, Option<LastApplied>) {
    use crate::node::PushAnswer;
    let txid = hex_of(&id);
    // THE ACCOUNT'S SEQUENCE WAS USED: a transaction of the account signed
    // somewhere else was applied first. This one was not (it was sent
    // once, and this is the answer to that push). It is NOT signed again
    // here: a signature is given for one digest, after the person said
    // yes to it. The person is told, in a plain sentence, and what they
    // send next has a sequence above the chain's last.
    if sequence_refusal_of(&pushed).is_some() {
        return (
            Err(anyhow!("{}", failure(kind::CHAIN, SIGNED_ELSEWHERE))),
            None,
        );
    }
    let refusal = |error: &str| -> anyhow::Error {
        // The account's auth service did not take this terminal's key:
        // the key was replaced since this terminal signed in (that is
        // how its access is taken back, from the browser).
        if error.contains(refused_key) {
            anyhow!("{}", failure(kind::KEY_REPLACED, KEY_WAS_REPLACED))
        } else if error.contains(OUT_OF_FUEL) {
            // The payer has no fuel.
            anyhow!("{}", failure(kind::OUT_OF_FUEL, out_of_fuel(error)))
        } else {
            // The service's own sentence.
            anyhow!("{}", failure(kind::CHAIN, error))
        }
    };
    match pushed {
        // REFUSED BY THE NODE (status 500, or a failed trial's `refusal`
        // in a reply of status 200): nothing was applied. The
        // service's own words, or the sentence of the node's cause; which
        // action it was is logged for whoever develops (`step`), and the
        // plugin is given the words alone, as one text.
        Ok(PushAnswer::Refused(refused)) => {
            if let Some(step) = refused.step() {
                crate::dev_log(&format!("transaction {txid}: refused at {step}"));
            }
            (Err(refusal(&refused.words())), None)
        }
        // Sent, and no word of what became of it: it may still be applied.
        // (Also what the node says when it ends the wait itself: the block
        // was not published, or the node is stopping.)
        Err(error) => (
            Err(anyhow!(
                "{}",
                failure(kind::UNKNOWN_OUTCOME, format!("{error:#}"))
            )),
            None,
        ),
        // The node's own word that it did not look at the transaction:
        // not a refusal by any service, and nothing to wait for. (For
        // want of a session: where there was no sign-in to renew for it.
        // Every other one that says so goes to the sign-in, and does not
        // come here: [`Driver::push_answered`].)
        Ok(PushAnswer::NotTried(words)) | Ok(PushAnswer::NoSession(words)) => (
            Err(anyhow!(
                "{}",
                failure(
                    kind::HOST,
                    format!("{NOT_TRIED}. The node's words: {words}")
                )
            )),
            None,
        ),
        Ok(PushAnswer::Answered(reply)) => match (reply.outcome.as_str(), reply.block.clone()) {
            // In a published block, which the reply names with its id. With
            // it, what the submitting plugin's own actions answered where
            // the reply has that of the block's execution ([`OwnActions`]).
            ("ok", Some(block)) if block.number > 0 => {
                let block = psibase_client_plugin::stamp::Stamp {
                    number: block.number,
                    id: block.id,
                };
                let answers = whose.answers(&reply);
                // Once for an applied transaction, and with no answer's
                // value ([`OwnActions::said`]).
                crate::dev_log(&format!(
                    "transaction {txid}: applied in block {}. {}",
                    block.number,
                    whose.said(&reply, &answers)
                ));
                (
                    Ok(psio::to_pssz(&host::Applied {
                        id: Some(id),
                        block: Some(block.clone()),
                        answers,
                    })),
                    Some(LastApplied { block }),
                )
            }
            // The node said "ok" of something less than a block: not a
            // receipt, and not a refusal either.
            ("ok", _) => (
                Err(anyhow!(
                    "{}",
                    failure(
                        kind::UNKNOWN_OUTCOME,
                        format!(
                            "the node answered at the level `{}` and named no block",
                            reply.level
                        )
                    )
                )),
                None,
            ),
            // The trial failed, it failed in a block, or it expired: the
            // node's plain words (the trace's error where there is one).
            (outcome, _) => {
                let words = reply.error.filter(|e| !e.is_empty()).or_else(|| {
                    reply
                        .trace
                        .as_ref()
                        .and_then(|trace| trace.error_text())
                        .filter(|e| !e.is_empty())
                });
                (
                    Err(refusal(&words.unwrap_or_else(|| {
                        format!("the transaction was not applied ({outcome})")
                    }))),
                    None,
                )
            }
        },
    }
}

fn push_after(floor: u32, told_of: u32, session: bool) -> Option<u32> {
    Some(floor.max(told_of)).filter(|block| session && *block > 0)
}

/// A subscription that was answered and has been kept since for this long
/// (milliseconds) was of use to its plugin: let go of later it is no
/// failure ([`Driver::let_go`]), and one that was first answered after
/// its app's last failure ends the app's row and count
/// ([`Driver::ends_the_record`]). The browser host's `KEPT_MS` (host.ts),
/// the same length.
const KEPT_MS: u64 = 1000;

/// How many subscriptions in a row an app's plugin may let go of as soon
/// as each was answered before the app's next ones are held WHATEVER THEY
/// ASK: at the eighth. A plugin that changes its query in every turn would
/// otherwise ask the node in every turn. The browser host's `SHORT_ROW`.
const SHORT_ROW: u32 = 8;

/// WHY the bar says "not live" where the app in front has a subscription
/// that is held ([`Driver::said_to`]). NOT the browser host's
/// `HELD_REASON` word for word ("... until your next action here"): an
/// action INSIDE THE WAIT passes nothing on ([`Driver::pass_on`]), so the
/// sentence names the wait. It names no length: the bar is drawn when
/// something happens, not when time passes, and "after a short wait" is
/// as true when the wait is over as inside it (2 s, doubling, a minute
/// at most: [`Driver::wait_of`]).
const HELD_REASON: &str = "updates are on hold: act here after a short wait";

/// WHAT A COMMAND IS TOLD that ends because a subscription is held and
/// nothing is on its way that could bring its answer
/// ([`Driver::not_live`]), after the kind every such end has
/// ([`kind::NOT_LIVE`]: the words begin `not-live: `): which apps' updates
/// are on hold and why. `{apps}`: the apps whose held subscriptions are
/// that command's own.
const AT_THE_HOLD: &str = "updates of {apps} are on hold since a subscription came to nothing, and this command has no answer.";

/// And then WHO ASKS AGAIN, which is not the same in the two places these
/// words show ([`Driver::who_asks_again`]):
///   - a run of ONE command (`psicl call`, `psicl <app> <command>`,
///     `psicl send` to another network) ends with it, and what holds the
///     subscription ends with the run: nothing there promises a wait;
///   - in a SESSION the hold stands for the commands after this one, and
///     a command passes on only when the wait is over. `{wait}`: what is
///     left of it now, in whole seconds, rounded up ([`seconds_said`]);
///     where nothing is left, the next command is one that asks.
const A_NEW_RUN_ASKS: &str = " This run does not ask again; a new run asks again at once.";
const A_LATER_COMMAND_ASKS: &str = " A command sent in {wait} or later asks again.";
const THE_NEXT_COMMAND_ASKS: &str = " The next command asks again.";

/// WHAT SUCH A COMMAND IS TOLD IN THEIR PLACE WHERE NOBODY IS SIGNED IN and
/// the node knows this client as a guest: nothing of a service is followed
/// for a guest, its plugin's subscription was failed as not signed in, and
/// the next command's is failed the same. So nothing "asks again": signing
/// in comes first. The same in a session and in a run of one command.
const NOBODY_IS_SIGNED_IN: &str = "nobody is signed in, so updates of {apps} are not followed, and this command has no answer. Sign in first.";

/// And after either, what is known of the transactions that were sent
/// while that command ran ([`Known`]), so that nobody sends one again that
/// was applied, each in the sentence that is true of whose it was
/// ([`Whose`]) AND OF HOW MANY WENT ([`Known::said_at_the_hold`]):
///   - the command sent one, and it was applied; it sent several
///     (`{sent}`), and `{applied}` of them were;
///   - `{app}` sent one of its own accord that was applied; several
///     (`{applied}`) of those it sent were;
///   - the outcome of one is not known; of several (`{many}`).
const APPLIED_ALL_THE_SAME: &str = " The transaction this command sent was applied.";
const SOME_OF_ITS_OWN_APPLIED: &str =
    " Of the {sent} transactions this command sent, {applied} applied.";
const APPLIED_OF_ITS_OWN_ACCORD: &str =
    " A transaction {app} sent of its own accord while this command ran was applied.";
const SEVERAL_OF_ITS_OWN_ACCORD: &str =
    " {applied} transactions {app} sent of its own accord while this command ran were applied.";
const OUTCOME_NOT_KNOWN: &str = " The outcome of a transaction sent while this command ran is not known: look before sending it again.";
const OUTCOMES_NOT_KNOWN: &str = " The outcomes of {many} transactions sent while this command ran are not known: look before sending them again.";

/// A length of time as the words above name it: whole seconds.
fn seconds_said(seconds: u64) -> String {
    match seconds {
        1 => "1 second".to_string(),
        many => format!("{many} seconds"),
    }
}

/// "1 was" and "3 were": how many of several, with its verb.
pub fn was_or_were(many: usize) -> String {
    match many {
        1 => "1 was".to_string(),
        many => format!("{many} were"),
    }
}

/// What a command's run says on its error stream of a transaction that
/// was applied and was not the command's own (`main.rs`), after the block
/// it is in: `{app}` sent it of its own accord while the command ran.
pub const SENT_OF_ITS_OWN_ACCORD: &str =
    "a transaction {app} sent of its own accord while this command ran";

/// The same where SEVERAL of that app's were applied (`{applied}`): the
/// block is the newest's.
pub const SEVERAL_SENT_OF_ITS_OWN_ACCORD: &str =
    "the newest of {applied} applied transactions {app} sent of its own accord while this command ran";

/// What it says after the block of the command's own where THE COMMAND
/// SENT SEVERAL (`{sent}`): how many of them were applied (`{applied}`:
/// [`was_or_were`]), and that the block is the newest's.
pub const SOME_OF_THOSE_IT_SENT: &str =
    "of the {sent} transactions this command sent, {applied} applied (the newest in this block)";

/// And what a FAILED run says there where the outcome of one is not
/// known, and of several (`{many}`).
pub const A_RUNS_OUTCOME_NOT_KNOWN: &str = "the outcome of a transaction sent while this command ran is not known: look before sending it again";
pub const A_RUNS_OUTCOMES_NOT_KNOWN: &str = "the outcomes of {many} transactions sent while this command ran are not known: look before sending them again";

/// HOW A FAILED RUN OF A COMMAND ENDS (`psicl call`, `psicl <app>
/// <command>`, `psicl send`): this process's exit status, by what is
/// known of the transactions that were sent while the command ran
/// ([`Known::failed_status`]). EACH FIGURE IS WRITTEN HERE AND NOWHERE
/// ELSE. (A command that is answered ends 0, whatever was sent.)
pub mod status {
    /// Failed; no transaction that was sent while the command ran is
    /// known to be applied, and none has an outcome that is not known.
    /// Also every failure that is not a command's.
    pub const FAILED: i32 = 1;
    /// Failed, and a transaction that was sent while the command ran WAS
    /// APPLIED: its block is said and written down as after a success
    /// (`psicl send` says it and writes none down: a send that comes to
    /// its end writes none).
    pub const APPLIED: i32 = 3;
    /// Failed, and THE OUTCOME of a transaction that was sent while the
    /// command ran IS NOT KNOWN; none is known to be applied.
    pub const NOT_KNOWN: i32 = 4;
}

/// WHOSE A TRANSACTION IS that was sent while a command ran
/// ([`SentMeanwhile`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    /// The command's own: the command's request is at the root of the call
    /// that sent it ([`HostCall::root`]).
    TheCommands,
    /// This app's, SENT OF ITS OWN ACCORD while the command ran: no
    /// request of a view is at the root of the call its plugin made.
    OwnAccord(String),
}

/// THE TRANSACTIONS THAT WERE SENT WHILE A COMMAND OF THIS RUN RAN, and
/// what became of each: the ONE record that a failed run's exit status,
/// what the run says and writes down of an applied transaction, a
/// session's members and the words of an end at the hold all go by
/// ([`Driver::known`]).
///
/// WHICH ARE IN IT is decided in one place
/// ([`Driver::counts_for_the_command`]): one whose sending was asked for
/// for the command's request, or of a plugin's own accord. NEVER ANOTHER
/// VIEW'S REQUEST'S.
///
/// WHILE IT RAN: a one-shot run has one command, with every turn of
/// `psicl <app> <command>`, and one record. In a session each `call` line
/// is a command and BEGINS A NEW RECORD ([`Driver::new_command`]), and
/// what the line says is read when the line ends: so one that was asked
/// for before the line began is not in its record, whenever its answer
/// comes, and one asked for after it ended is in a record nobody reads.
/// (The driver's own last applied block, [`Driver::last_applied`], is of
/// every transaction this process sent and is not looked at for any of
/// this.)
#[derive(Debug, Default)]
struct SentMeanwhile {
    /// Every one whose sending was asked for (the broker's number of its
    /// call), and whose it is.
    asked: Vec<(u64, Whose)>,
    /// Those of them that were signed and pushed and have no answer yet.
    at_the_node: Vec<u64>,
    /// How many of the command's own were signed and pushed, whatever
    /// became of each.
    sent: usize,
    /// Those that were applied, in the order their answers came: the
    /// block each is in, and whose it is.
    applied: Vec<(u32, Whose)>,
    /// How many were answered with no word of what became of them
    /// ([`kind::UNKNOWN_OUTCOME`]).
    no_word: usize,
}

impl SentMeanwhile {
    /// The sending of one was asked for, by the call `id`.
    fn asked(&mut self, id: u64, whose: Whose) {
        self.asked.push((id, whose));
    }

    /// The transaction of the call `id` was signed and is pushed: from
    /// here its outcome is not known until its answer comes.
    fn pushed(&mut self, id: u64) {
        let Some((_, whose)) = self.asked.iter().find(|(asked, _)| *asked == id) else {
            return;
        };
        if !self.at_the_node.contains(&id) {
            self.sent += usize::from(*whose == Whose::TheCommands);
            self.at_the_node.push(id);
        }
    }

    /// What became of the pushed transaction of the call `id` is known:
    /// applied in the block `applied_in`; or, with none, whether no word
    /// came of what became of it (`no_word`: false where it is known that
    /// it was not applied). One that is not in this record, or was not
    /// pushed, changes nothing.
    fn ended(&mut self, id: u64, applied_in: Option<u32>, no_word: bool) {
        let Some(at) = self.at_the_node.iter().position(|pushed| *pushed == id) else {
            return;
        };
        self.at_the_node.remove(at);
        let whose = self.asked.iter().find(|(asked, _)| *asked == id);
        match (applied_in, whose) {
            (Some(block), Some((_, whose))) => self.applied.push((block, whose.clone())),
            _ => self.no_word += usize::from(no_word),
        }
    }

    /// WHAT IS KNOWN NOW ([`Known`]).
    fn known(&self) -> Known {
        Known {
            applied: self.applied.clone(),
            not_known: self.no_word + self.at_the_node.len(),
            sent: self.sent,
        }
    }
}

/// WHAT IS KNOWN OF THE TRANSACTIONS THAT WERE SENT WHILE A COMMAND RAN
/// ([`Driver::known`]): the one value everything that is said of them,
/// and a failed run's exit status, is made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Known {
    /// Those that WERE APPLIED, in the order their answers came: the
    /// block each is in, and whose it is.
    pub applied: Vec<(u32, Whose)>,
    /// How many have AN OUTCOME THAT IS NOT KNOWN: answered with no word
    /// of what became of it, or pushed and not answered.
    pub not_known: usize,
    /// How many THE COMMAND SENT ITSELF (signed and pushed), whatever
    /// became of each: what "one of two" is counted against.
    pub sent: usize,
}

impl Known {
    /// THE EXIT STATUS OF A RUN WHOSE COMMAND FAILED ([`status`]), whatever
    /// the failure was. Where one was applied and another's outcome is not
    /// known: the applied one's.
    pub fn failed_status(&self) -> i32 {
        match (self.applied.is_empty(), self.not_known) {
            (false, _) => status::APPLIED,
            (true, 0) => status::FAILED,
            (true, _) => status::NOT_KNOWN,
        }
    }

    /// The newest block one of them was applied in: what is written down
    /// for the command after this one, and what a session's line names.
    pub fn block(&self) -> Option<u32> {
        self.applied.iter().map(|(block, _)| *block).max()
    }

    /// The newest block ONE OF THE COMMAND'S OWN was applied in.
    pub fn its_own(&self) -> Option<u32> {
        let own = |(block, whose): &(u32, Whose)| (*whose == Whose::TheCommands).then_some(*block);
        self.applied.iter().filter_map(own).max()
    }

    /// The apps whose plugin SENT ONE OF ITS OWN ACCORD that was applied,
    /// each once, in the order their first answers came, with the newest
    /// block one of that app's was applied in.
    pub fn of_their_own_accord(&self) -> Vec<(&str, u32)> {
        let mut apps: Vec<(&str, u32)> = Vec::new();
        for (block, whose) in &self.applied {
            let Whose::OwnAccord(app) = whose else {
                continue;
            };
            match apps.iter_mut().find(|(named, _)| *named == app.as_str()) {
                Some((_, newest)) => *newest = (*newest).max(*block),
                None => apps.push((app.as_str(), *block)),
            }
        }
        apps
    }

    /// How many OF THE COMMAND'S OWN were applied.
    pub fn applied_of_its_own(&self) -> usize {
        let own = |(_, whose): &&(u32, Whose)| *whose == Whose::TheCommands;
        self.applied.iter().filter(own).count()
    }

    /// How many that `app` sent OF ITS OWN ACCORD were applied.
    pub fn applied_of(&self, app: &str) -> usize {
        let its = |(_, whose): &&(u32, Whose)| matches!(whose, Whose::OwnAccord(of) if of == app);
        self.applied.iter().filter(its).count()
    }

    /// WHAT THE WORDS OF AN END AT THE HOLD SAY OF IT, after their own
    /// sentences ([`AT_THE_HOLD`]): nothing; that one of the command's own
    /// was applied, or how many of those it sent; of each app, that one it
    /// sent of its own accord was, or how many; and that an outcome is not
    /// known, or of how many. Each where it is so. NO SENTENCE SAYS "THE
    /// TRANSACTION" WHERE THE COMMAND SENT TWO.
    fn said_at_the_hold(&self) -> String {
        let mut said = String::new();
        match (self.applied_of_its_own(), self.sent) {
            (0, _) => {}
            (_, 0 | 1) => said.push_str(APPLIED_ALL_THE_SAME),
            (applied, sent) => said.push_str(
                &SOME_OF_ITS_OWN_APPLIED
                    .replace("{sent}", &sent.to_string())
                    .replace("{applied}", &was_or_were(applied)),
            ),
        }
        for (app, _) in self.of_their_own_accord() {
            let words = match self.applied_of(app) {
                0 | 1 => APPLIED_OF_ITS_OWN_ACCORD.to_string(),
                several => SEVERAL_OF_ITS_OWN_ACCORD.replace("{applied}", &several.to_string()),
            };
            said.push_str(&words.replace("{app}", app));
        }
        match self.not_known {
            0 => {}
            1 => said.push_str(OUTCOME_NOT_KNOWN),
            many => said.push_str(&OUTCOMES_NOT_KNOWN.replace("{many}", &many.to_string())),
        }
        said
    }
}

/// A COMMAND THAT WAITS FOR ITS PLUGIN ([`Driver::command_begins`]): one
/// request of a command's (a command that takes several turns asks one
/// for each).
struct Waits {
    /// Its request: the root of every call that is made for it
    /// ([`HostCall::root`]).
    root: u64,
    /// The app it was sent to: the one whose plugin was asked.
    app: String,
}

/// What a plugin asked to subscribe to, AS THE PLUGIN MADE THE REQUEST: its
/// content type and its body, compared exactly (the browser host's
/// `sameAs`). How the same query asked again is known.
type Asks = (String, Vec<u8>);

/// AN APP WHOSE SUBSCRIPTIONS CAME TO NOTHING, one after another (the
/// browser host's `failedSubs`): what holds its next ones
/// ([`Driver::held_now`]) and for how long at least ([`Driver::wait_of`]).
struct Failed {
    /// How many in the row count for the wait.
    count: u32,
    /// When the last came to nothing, by the driver's clock.
    at: u64,
    /// A moment after the wait passed the app's subscriptions on: none of
    /// its is held until the next comes to nothing.
    passed: bool,
    /// How many of the row were answered and let go of at once.
    short: u32,
    /// The queries that are held when they are asked again: each one the
    /// plugin let go of as soon as it was answered. None: EVERY query of
    /// the app's is held (the node refused one, one could not be made
    /// ready, an answer could not be read, nobody is signed in, the
    /// network no longer takes the sign-in, or the row is at its bound).
    same: Option<HashSet<Asks>>,
}

/// UNDER THIS NAME, WHICH NO APP CAN HAVE, THE RECORD OF WHAT CAME TO
/// NOTHING ([`Failed`]) IS THE EVENT SOCKET'S OWN: the sign-ins of the
/// account's that its connection waited for and that could not be made,
/// one after another (`renewal`: `renewed`). ONE RECORD, ONE WAIT, ONE
/// MOMENT, as for an app's subscriptions: while it stands a subscription
/// begins no sign-in for the socket; a moment of any view that comes not
/// sooner than the wait ends that ([`Driver::moment`]); and the wait grows
/// with each further one that could not be made. It leaves where the
/// socket is told to connect.
const THE_SOCKETS_SIGN_IN: &str = "(the event socket's sign-in)";

/// UNDER A NAME THAT BEGINS SO, WHICH NO APP CAN HAVE, AND GOES ON WITH A
/// NETWORK'S ADDRESS, THE RECORD OF WHAT CAME TO NOTHING ([`Failed`]) IS
/// OF THE CARRIES TO THAT NETWORK ([`Driver::carrys_record`]): the
/// sign-ins this session's carries made for the account's session there
/// that came to nothing, one carry after another
/// ([`Driver::carry_ended`]). ONE RECORD FOR A NETWORK, ONE WAIT, ONE
/// MOMENT: while it stands a carry to that network is answered at once
/// and opens nothing ([`Driver::carry_waits`]); a moment of THE BRIDGE'S
/// view that comes not sooner than the wait ends that
/// ([`Driver::moment`]), and no other app's moment does; and the wait
/// grows with each further carry whose sign-in came to nothing. It
/// leaves with a carry whose sign-in there was made.
const A_CARRYS_SIGN_IN_ON: &str = "(a carry's sign-in on ";

/// How often an answer of too early a block is asked for again, and how
/// long apart: about 10 s in all. Then the answer is given as it is.
/// FOR A SUBSCRIPTION "too early" is below the floor ([`Driver::floor`]:
/// the block of the session's own last applied transaction, or
/// `--at-least-block`, whichever is higher), AND THIS IS A CLOCK THAT
/// ASKS THE NODE: its query is let go of at the node and sent again
/// 300 ms later ([`Msg::Subscribe`]), whether or not its app's next
/// subscriptions are held meanwhile.
const ASK_AGAIN: (u32, Duration) = (34, Duration::from_millis(300));

/// The answer to a query A PLUGIN MADE OF ITS OWN SERVICE (`query`, `read`,
/// `read_at`), of block `at_least` or later where one is asked for
/// (`--at-least-block`): an answer the node stamps with an earlier block
/// is asked for again. An answer with no stamp is taken as it is. A query
/// the node did not answer fails AS THE NODE CLIENT SAYS IT: what becomes
/// of it (a quiet renewal of the sign-in, or the plugin told in the host's
/// words, [`told_the_plugin`]) is settled where the answer arrives
/// ([`Driver::read_answered`]).
async fn read_at_least(
    node: &Node,
    service: &str,
    request: &host::Query,
    at_least: u32,
    why: &str,
) -> Result<psibase_client_plugin::stamp::Stamped> {
    answer_at_least(service, at_least, why, || {
        node.read(service, &request.content_type, request.body.clone())
    })
    .await
}

/// Why a plugin's read of its own service came to nothing, AS THE PLUGIN IS
/// TOLD IT; and so the host's read of what accounts are called, made for a
/// plugin's `account_of` or `account_names` ([`Driver::read_names`]): one
/// road, one set of words. Where the node answered with a status that is no
/// success, or with its sign that the token the read went with was passed
/// over ([`crate::node::QueryRefused`]): a failure with its kind, in the words
/// the browser's host and a subscription's refusal have
/// ([`crate::node::QueryRefused::told_plugin`]), and not the node client's
/// own sentence: that begins with the service's name, which is no kind, so
/// a plugin would take it for a failure of its own module.
///
/// WHERE THE REQUEST ITSELF FAILED and came to no answer of the node that
/// its client read whole ([`crate::node::the_request_itself_failed`]: the
/// node was not reached; or, the answer's head already come, the answer
/// was a redirect, the connection was lost while the body came, the body
/// does not unpack): a failure OF THE KIND `host`, and after the kind the
/// node client's sentence, whole, as it was told before with no kind. The
/// host could not do what was asked of it; the plugin's own module said
/// nothing. AND SO THE HOST'S OWN REQUEST FOR A SERVICE'S DOOR, made for a
/// subscription in GraphQL text ([`Driver::door_answered`]): where it
/// fails as a request, its plugin is told the same.
///
/// Anything else as it is.
fn told_the_plugin(error: anyhow::Error) -> anyhow::Error {
    match error.downcast_ref::<crate::node::QueryRefused>() {
        Some(refused) => anyhow!("{}", refused.told_plugin()),
        None if crate::node::the_request_itself_failed(&error) => {
            anyhow!("{}", failure(kind::HOST, format!("{error:#}")))
        }
        None => error,
    }
}

/// [`read_at_least`], whichever way the node is asked (`read`).
async fn answer_at_least<Read, Answer>(
    service: &str,
    at_least: u32,
    why: &str,
    read: Read,
) -> Result<psibase_client_plugin::stamp::Stamped>
where
    Read: Fn() -> Answer,
    Answer: std::future::Future<Output = Result<psibase_client_plugin::stamp::Stamped>>,
{
    let mut answer = read().await?;
    for _ in 0..ASK_AGAIN.0 {
        match &answer.block {
            Some(block) if block.number < at_least => {
                // (Said for whoever looks: a read made for a block was
                // answered as of an earlier one.)
                crate::dev_log(&format!("{service}: a read for block {at_least} ({why}) was answered as of block {}: asked again", block.number));
                tokio::time::sleep(ASK_AGAIN.1).await;
                answer = read().await?;
            }
            _ => break,
        }
    }
    Ok(answer)
}

/// What the event socket is asked for a plugin's subscription: the node
/// makes the query as a request to the service's host and sends its
/// answer, then the service's events. GraphQL text goes to `/graphql` (the
/// node's default content type); a pql request to `/pql` as the bytes it
/// is (`host::door`), said to be what they are (`application/x-pql`:
/// [`crate::pql::posted_as`]), and comes back as the pql answer's bytes. A
/// query that is fetched and not posted (the pql schema) is not a subscription.
/// `to_break`: the development switch that sends a query the service
/// refuses in place of the next ones.
fn subscription(
    sub: u32,
    app: &str,
    request: host::Query,
    to_break: Option<&mut u32>,
) -> Result<events::Command> {
    let (mut target, mut content_type, mut query) = match host::door(&request.content_type) {
        Some(door) if door.method == "POST" => (
            door.path,
            crate::pql::posted_as(&door).map(str::to_string),
            request.body,
        ),
        Some(_) => {
            return Err(anyhow!(
                "{}",
                failure(
                    kind::HOST,
                    format!("{} is read, not subscribed to", request.content_type)
                )
            ))
        }
        None => {
            // GraphQL text, or a form the service's `/graphql` takes: text.
            if std::str::from_utf8(&request.body).is_err() {
                return Err(anyhow!(
                    "the event socket carries a query for /graphql as text"
                ));
            }
            (
                "/graphql",
                Some(request.content_type).filter(|t| t != host::GRAPHQL),
                request.body,
            )
        }
    };
    if let Some(left) = to_break.filter(|left| **left > 0) {
        *left -= 1;
        (target, content_type, query) =
            ("/graphql", None, b"query { psiclTestNoSuchField }".to_vec());
    }
    Ok(events::Command::Subscribe {
        sub,
        service: app.to_string(),
        target: target.to_string(),
        query,
        content_type,
    })
}

/// A question only psicl asks: drawn by psicl, answered to psicl.
#[derive(Debug, Clone)]
pub struct Question {
    /// The app on whose behalf it is asked.
    pub app: String,
    pub title: String,
    pub lines: Vec<String>,
    pub kind: QuestionKind,
}

#[derive(Debug, Clone)]
pub enum QuestionKind {
    /// `host.ask`: the index of a choice goes back to the plugin.
    Ask { call: u64, choices: Vec<String> },
    /// A transaction to sign, or not.
    Sign { call: u64 },
    /// The vault's passphrase, for a transaction that waits.
    Passphrase { call: u64 },
    /// `host.pick_files`: psicl's own chooser of files ([`crate::files`]);
    /// handles to what was chosen go back to the plugin.
    Pick {
        call: u64,
        options: host::PickOptions,
    },
    /// `host.save_file`: the chooser, for where a file is kept.
    Save { call: u64, name: String },
    /// `host.outside` for a host that is not on the user's list: psicl's
    /// own question. Yes is remembered and the request is made.
    Outside {
        call: u64,
        app: String,
        via: String,
        host: String,
        request: host::OutsideRequest,
    },
    /// psicl's own question before it finishes transfers on another
    /// network as the person's account there ([`crate::across`]).
    Across { id: u64 },
    /// `host.background_ask` of an app the person was never asked about
    /// ([`crate::background`]): psicl's own question. Allow and Not now
    /// are kept as the app's switch; closed with neither, nothing is.
    /// `waiting`: the plugin's calls it answers, each with the view's
    /// request it was made in and the terminal whose view made that
    /// request (a second ask joins the question that is up, from
    /// whichever terminal's view: at most [`MOST_JOINED`] for each).
    Background {
        app: String,
        reason: String,
        waiting: Vec<(u64, u64, SeatId)>,
    },
}

impl Question {
    pub fn choices(&self) -> Vec<String> {
        match &self.kind {
            QuestionKind::Ask { choices, .. } => choices.clone(),
            QuestionKind::Sign { .. } => vec!["Sign and send".to_string(), "Cancel".to_string()],
            QuestionKind::Outside { .. } => {
                vec!["Allow, and remember".to_string(), "Not now".to_string()]
            }
            QuestionKind::Across { .. } => {
                vec!["Yes, from now on".to_string(), "Not now".to_string()]
            }
            QuestionKind::Background { .. } => vec!["Allow".to_string(), "Not now".to_string()],
            QuestionKind::Passphrase { .. }
            | QuestionKind::Pick { .. }
            | QuestionKind::Save { .. } => vec![],
        }
    }
    /// It is answered in psicl's chooser of files, which takes the
    /// view's whole region, and not in a box over the view.
    pub fn is_chooser(&self) -> bool {
        matches!(
            self.kind,
            QuestionKind::Pick { .. } | QuestionKind::Save { .. }
        )
    }
    /// The number of the plugin's request it answers.
    pub fn call(&self) -> u64 {
        match &self.kind {
            QuestionKind::Ask { call, .. }
            | QuestionKind::Sign { call }
            | QuestionKind::Passphrase { call }
            | QuestionKind::Pick { call, .. }
            | QuestionKind::Save { call, .. }
            | QuestionKind::Outside { call, .. } => *call,
            QuestionKind::Across { id } => *id,
            QuestionKind::Background { waiting, .. } => {
                waiting.first().map_or(0, |(call, _, _)| *call)
            }
        }
    }
    pub fn is_secret(&self) -> bool {
        matches!(self.kind, QuestionKind::Passphrase { .. })
    }
    /// THE APP WHOSE PLUGIN'S CALL LED TO THE QUESTION: the app it is
    /// asked for, but for a request to a host outside the network, which
    /// another app's plugin may make for the view's app (`via`).
    pub fn asker(&self) -> &str {
        match &self.kind {
            QuestionKind::Outside { via, .. } => via,
            _ => &self.app,
        }
    }
}

pub enum Answer {
    Choice(usize),
    Text(String),
    /// What the user chose in the chooser of files, and whether it showed
    /// the names that begin with `.` (a chosen folder then has them).
    Files(Vec<PathBuf>, bool),
    /// Esc: the question is refused.
    Dismiss,
    /// Nobody answered, and nobody said no: there is no terminal to ask
    /// (what asked is nobody's), or the terminal left with the question
    /// open. See [`no_terminal`].
    Gone,
}

/// "Nobody is there to be asked": the host's OWN refusal, of the kind
/// `needs-user`, and never the user's `declined`: nobody was asked, so
/// nobody said no. It travels as `needs-user: no-terminal: <sentence>`. A
/// module tells it from a decision that waits in an app's view (the other
/// `needs-user`, which names that app and a request: `Error::needed`) by
/// that first word; `needed()` is none for it.
///
/// The word and the refusal's form are NOT this file's: they are the one
/// public constant `psibase_client_plugin::NO_TERMINAL` and the one
/// builder `psibase_client_plugin::no_terminal`, which a plugin reads with
/// `Error::is_no_terminal()`. Nothing here spells the word.
///
/// It CONSUMES NOTHING: no question was shown, nothing was approved,
/// nothing was signed, and the host keeps no record of the refusal (the
/// transaction it was about is forgotten whole, as one the plugin never
/// submitted). And it LEAVES THE REQUEST ASKABLE: the same call, made
/// again for a terminal that is there, is asked there.
pub use psibase_client_plugin::no_terminal;

struct Sub {
    call: u64,
    app: String,
    /// What was asked, to ask it again where its answer is of too early a
    /// block (below the session's own last applied transaction, or below
    /// `--at-least-block`), and how often that was done.
    command: Option<events::Command>,
    asked_again: u32,
    /// The block its query was answered at, once it was.
    answered: Option<u32>,
    /// When its query was FIRST answered, by the driver's clock. An answer
    /// that comes again for the same number does not move it: how long a
    /// subscription was kept, and whether it was answered after a
    /// failure, are counted from its first answer
    /// ([`Driver::kept_long`], [`Driver::ends_the_record`]).
    /// None: not yet; or it is the chain's head, which is no query of a
    /// service: nothing that can come to nothing or be of use
    /// ([`Driver::let_go`]).
    at: Option<u64>,
    /// What its plugin asked for, as the plugin made the request.
    request: Asks,
    /// `--at-least-block` of the terminal whose request led to it.
    at_least: u32,
    /// The last block the subscriber was sent an update of.
    told: u32,
    /// The subscription's GraphQL text as this host compiled it for a
    /// service that takes pql: how its answer is read ([`crate::pql`]).
    /// None: the query went as the plugin gave it.
    compiled: Option<crate::pql::Compiled>,
}

impl Sub {
    /// Whether the subscriber is sent an update of `block` that carries
    /// `events` events; moves `told` on. A BLOCK IS ANNOUNCED ONCE: the
    /// socket says a block twice where it holds something for the
    /// subscription (its events when the transaction is applied, then the
    /// head's notice when the block is published), and a plugin says "as
    /// of block N" for each update it gets. Events are always delivered;
    /// an update that carries none is sent only for a block above the last
    /// one told.
    fn tells_of(&mut self, block: u32, events: usize) -> bool {
        if events == 0 && block <= self.told {
            return false;
        }
        self.told = self.told.max(block);
        true
    }
}

/// A head's time as an update says it: whole seconds since 1970, as the
/// node said it with the block's events ([`Head`]).
fn block_seconds(head: &Head) -> Option<u32> {
    Some(head.time)
}

/// The time of `block` for an update, where only the head's is known: the
/// head's if `block` is the head, and none otherwise.
fn time_if_head(head: &Option<Head>, block: u32) -> Option<u32> {
    match head {
        Some(head) if head.block == block => block_seconds(head),
        _ => None,
    }
}

struct Tables {
    store: Store,
    path: PathBuf,
}

/// How a session answers questions when nobody is there to ask.
#[derive(Debug, Clone, Default)]
pub struct Unattended {
    /// Sign what plugins submit without asking (`--yes`).
    pub approve: bool,
}

/// THE MOST PRESENTATIONS ONE APP HAS QUEUED AT ONE TERMINAL
/// ([`Terminal::presentations`]). A plugin's `present` queues one for the
/// terminal whose view's request it serves, and one delivery of a module
/// is bounded in its bytes and not in how many calls it makes. ONE MORE
/// IS NOT QUEUED: it is ended undecided, as where nobody is there to be
/// shown it, and nothing that is queued is pushed out. It is a count of
/// what is queued now: what the terminal took, and what was ended, is not
/// in it. PER APP AND TERMINAL: with a most for the terminal alone, one
/// app that fills it has every other app's presentation refused there.
pub const MOST_QUEUED: usize = 64;

/// THE MOST QUESTIONS ONE APP HAS WAITING AT ONE TERMINAL
/// ([`Terminal::questions`]), the open one among them. Every question a
/// person is asked goes through [`Driver::ask`], and a plugin asks as
/// often as it likes while it serves a view's request: one delivery of a
/// module is bounded in its bytes and not in how many calls it makes. ONE
/// MORE IS NOT ASKED: what waited for its answer is refused as the host's
/// own ([`Driver::not_asked`]), and nothing that waits is pushed out. It
/// is a count of what waits now: a question that is answered makes room.
/// PER APP AND TERMINAL, as the most of presentations is: the app is the
/// one whose plugin's call led to the question ([`Question::asker`]).
pub const MOST_ASKED: usize = 64;

/// THE MOST CALLS OF ONE APP'S PLUGIN, MADE FOR ONE TERMINAL'S VIEW, THAT
/// WAIT ON THE APP'S ONE QUESTION WHETHER IT MAY SEND UNASKED
/// ([`QuestionKind::Background`]). That question is asked once, and each
/// further ask of the app joins it and waits for the same answer: such a
/// call does not go through [`Driver::ask`], and a plugin asks as often
/// as it likes while it serves a view's request. ONE MORE IS NOT TAKEN:
/// it is refused as the host's own, in the one sentence of a question
/// that is not asked ([`not_asked_words`]) and nothing after it; nothing
/// that waits is pushed out, and the question stays up. PER APP AND
/// TERMINAL, the terminal being the one whose view made the request the
/// call was made in: the app's view at another terminal is not shut out,
/// as for its questions. So the one question's list holds at most 64
/// calls for each terminal attached.
pub const MOST_JOINED: usize = 64;

/// What is ONE terminal's in a driver: its screen (what its views drew),
/// what its views asked the client for, the questions asked of the person
/// at it, and what that person gave beforehand (`--yes`, the passphrase,
/// `--at-least-block`). Everything else in a [`Driver`] (the broker, the
/// plugins, their subscriptions and tables, the vault's client) is the
/// user's, whichever terminal is used.
/// NEVER `Debug`: it holds its passphrases (`passphrase`, `kept`) while
/// it is attached (`crate::keep::never_debug`).
#[derive(Default)]
pub struct Terminal {
    /// What views said to the screen.
    pub frames: HashMap<String, Frame>,
    pub hints: HashMap<String, String>,
    /// The view that said it is done, until the terminal acts on it.
    pub view_done: Option<String>,
    /// Views asked for an app to be opened, or for the client's sign-in
    /// screen (with the app to open afterwards): each view that asked,
    /// with what it asked for last, until the terminal next settles. The
    /// terminal hears at most one of them and drops the rest
    /// (`tui::App::heard`).
    pub open_asked: Vec<(String, String)>,
    pub sign_in_asked: Vec<(String, String)>,
    /// The apps the terminal can open, and those it has opened: what a
    /// view is told when it asks (`apps`). The terminal keeps them.
    pub listed: Vec<String>,
    pub open_apps: Vec<String>,
    /// The questions asked of whoever sits here, the open one first.
    pub questions: VecDeque<Question>,
    /// Views to bring to the front for a decision, and decisions made,
    /// until the terminal acts on them. (Of one app at most
    /// [`MOST_QUEUED`] presentations are queued, and a request once.)
    pub presentations: VecDeque<Presentation>,
    /// THE REQUESTS THIS TERMINAL'S TURN TOOK FROM ITS QUEUE AND THAT HAVE
    /// NOT ENDED SINCE ([`Driver::take_presentations`]): the one it shows
    /// a view for, and within a turn those the turn has not come to yet.
    /// AND A REQUEST THAT IS HELD AGAIN, though no turn has taken it
    /// since: one presented anew for this terminal while an end of it
    /// still waited here ([`Terminal::dismissed`]). It is queued for the
    /// terminal then, and need not be the one the terminal shows.
    /// The end of a request is kept for this terminal only while the
    /// request is here ([`Driver::presentation_over`]).
    taken: HashSet<(String, String)>,
    /// The requests THIS TERMINAL HELD (`taken`) whose presentation is
    /// over, until the terminal acts on them: decided (its plugin's
    /// `dismiss`), or ended with nothing decided
    /// ([`Driver::presentation_undecided`]). One that is presented for
    /// this terminal anew leaves this list and is held again (`taken`).
    /// BETWEEN TWO TURNS OF THE TERMINAL `taken` and this list together
    /// hold the one request it shows, and beside it only requests that
    /// are queued for the terminal, or the one end of such a one that
    /// ended since: within the most of its queue ([`MOST_QUEUED`] of an
    /// app); within a turn, at most that and what the turn took.
    /// (What is held beside the one that is shown, between two turns,
    /// was presented anew for the terminal while an end of it still
    /// waited here, and is held again though no turn has taken it
    /// since. So it is queued: a `present` holds a request again only
    /// where it has it queued too, an end takes it out of both, and a
    /// turn leaves each request it took over, or shown.)
    pub dismissed: VecDeque<Presentation>,
    /// Apps whose client plugin was started again because it changed
    /// (`true`), or whose view is to be (`false`): until the terminal
    /// acts on it (each terminal starts its own view again).
    pub restarted: VecDeque<(String, bool)>,
    /// The network no longer takes this client's key for the signed-in
    /// account (it was replaced): until the terminal acts on it.
    pub key_replaced: bool,
    /// The network no longer takes this session's sign-in, and the host
    /// could not renew it (the key is locked, or the node does not take
    /// the token it gave: [`renewal`]): until the terminal acts on it.
    pub sign_in_not_taken: bool,
    /// Of the plugins' events since this terminal last asked, what its
    /// notice line reads: of each app its last `notice` that is a text,
    /// the newest last ([`Terminal::hear`]). One entry an app at most.
    heard: Vec<psibase_broker::Outside>,
    /// WHAT THIS TERMINAL'S PERSON IS TOLD OF TRANSACTIONS SENT IN THE
    /// BACKGROUND ([`Driver::acted`]): one for each, the oldest first,
    /// until the terminal's screen takes them for its bars. (A terminal
    /// with no screen has each written to its error stream at once.)
    pub acted: VecDeque<crate::background::Told>,
    /// A TRANSACTION SIGNED FOR THIS TERMINAL WAS SENT, and what the node
    /// made of it is known ([`Driver::push_ended`]: applied, or sent and
    /// refused): until the terminal's screen takes it for the mark on its
    /// bar. One that was refused before it was sent never sets it. It says
    /// that one was sent and not how many: a notice, not a record.
    pub sent: bool,
    /// The one pending wake of each view here ([`Driver::wake`]): which it
    /// is, and its timer.
    wakes: HashMap<String, (u64, tokio::task::AbortHandle)>,
    wake_turn: u64,
    /// What a browser delivered for this terminal's sign-in screen, with
    /// the number of the hand-off it came for ([`Msg::HandedOver`]): until
    /// the terminal takes it, at its next turn ([`Driver::handed_over`]).
    handed: Vec<(u64, crate::handoff::Delivery)>,
    pub quit: bool,
    /// The user asked to be somebody else (`Some(None)`: nobody): the
    /// session ends and another begins. One user per broker.
    pub switch: Option<Option<String>>,
    /// The home's session was changed by another process: what happened,
    /// in words. This terminal's session ends; the next is what the home says.
    pub followed: Option<String>,
    /// How this terminal's questions are answered when nobody is asked.
    pub unattended: Option<Unattended>,
    /// The passphrase given beforehand for this terminal's questions about
    /// a locked key: `$PSICL_PASSPHRASE` of the process that sits at the
    /// terminal. In a broker process it came with the terminal's hello and
    /// is kept for as long as that connection lasts; it is never written,
    /// never logged, and never used for another terminal's transaction.
    pub passphrase: Option<String>,
    /// The passphrases psicl keeps for keys it took in from the browser
    /// ([`crate::keep`]): this process's own store where it sits at the
    /// terminal; in a broker process what THIS terminal lent in its hello
    /// (and on the sign-in screen's asking), held as `passphrase` is: in
    /// memory, for as long as that connection lasts; never written, never
    /// logged, and never tried for another terminal's transaction or on
    /// another terminal's sign-in screen. (Every terminal of this user on
    /// this home lends from the same store, so each has it of its own.)
    pub kept: crate::keep::Kept,
    /// Read no earlier than this block (`--at-least-block`): an answer of
    /// an earlier block is asked for again, a bounded number of times.
    /// The client asks again; the node holds nothing.
    pub at_least: u32,
    /// Whether a view can be brought to the front here (a screen is
    /// open): otherwise a plugin's `present` is answered "not now".
    pub can_present: bool,
    /// Files the person NAMED on this terminal's command line
    /// (`psicl <app> <command> <file>…`): chosen by the user as much as
    /// in the chooser, and what the next `host.pick_files` of this
    /// terminal's request answers, once. `given_save`: likewise `-o
    /// <file>` for the next `host.save_file`.
    pub given_files: Option<Vec<PathBuf>>,
    /// What an unattended run says of its own workings on the error
    /// stream goes to the developer's log only ([`crate::across`]: the
    /// person reads psicl's own lines there).
    pub quiet: bool,
    pub given_save: Option<PathBuf>,
    /// Where this terminal's chooser of files opens: the directory the
    /// terminal's process was started in (none: this process's), and
    /// then the one a file was last chosen in.
    pub cwd: Option<PathBuf>,
}

impl Terminal {
    /// A plugin said an event. KEPT FOR THE TERMINAL IS WHAT IT READS OF
    /// THE PLUGINS' EVENTS, AND NO MORE: a `notice` whose body is a text,
    /// and of one app the last, the newest last (its notice line shows
    /// the last one handed to it that is not of the app in front:
    /// `tui::App::settle`). An event of another name, and a notice that
    /// is no text, is kept nowhere: the terminal reads nothing of it.
    /// So what a plugin says fills this list by one entry for its app,
    /// however much it says and whether or not the terminal takes it.
    fn hear(&mut self, event: &psibase_broker::Outside) {
        use psibase_client_plugin::envelope::app_of;
        if event.method != "notice" || psio::from_pssz::<(String,)>(&event.body).is_err() {
            return;
        }
        let app = app_of(&event.from);
        self.heard.retain(|kept| app_of(&kept.from) != app);
        self.heard.push(event.clone());
    }

    /// WHETHER AN END OF THIS REQUEST WAITED FOR THE TERMINAL
    /// ([`Terminal::dismissed`]); IT WAITS NO MORE. For whoever acts on
    /// that end in place of the terminal's turn, or makes it void: the
    /// turn that comes to a request it took and passes over it, the
    /// terminal that ended the request itself, and a `present` of the
    /// request for this terminal anew.
    pub fn take_end(&mut self, app: &str, request: &str) -> bool {
        let waited = self.dismissed.len();
        self.dismissed
            .retain(|ended| ended.app != app || ended.request != request);
        self.dismissed.len() < waited
    }

    /// WHETHER AN END OF THIS REQUEST WAITS FOR THE TERMINAL
    /// ([`Terminal::dismissed`]); IT WAITS ON. For the terminal that
    /// gives up the view of a request that is over before it read its
    /// list (`tui::App::leave_presentation`): the end stays for the
    /// turn that has the same request before it once more, and for the
    /// read of the list.
    pub fn end_waits(&self, app: &str, request: &str) -> bool {
        let mut ends = self.dismissed.iter();
        ends.any(|ended| ended.app == app && ended.request == request)
    }
}

/// NEVER `Debug`: its terminals hold passphrases (`Terminal::passphrase`,
/// `Terminal::kept`) while they are attached (`crate::keep::never_debug`).
pub struct Driver {
    pub broker: Broker,
    pub apps: Apps,
    node: Node,
    /// What makes requests to hosts outside the network ([`crate::outside`]); none: it could not be made, and none is.
    outside: Option<crate::outside::Client>,
    home: Home,
    pub user: String,
    pub chain: String,
    pub(crate) key: Option<String>,
    vault: VaultClient,
    pub(crate) tx: mpsc::UnboundedSender<Msg>,
    /// The questions of transfers being finished on another network ([`crate::across`]).
    pub(crate) across: crate::across::Open,
    rx: mpsc::UnboundedReceiver<Msg>,
    socket: Option<mpsc::UnboundedSender<events::Command>>,
    subs: HashMap<u32, Sub>,
    next_sub: u32,
    /// By app: its subscriptions that came to nothing, one after another.
    /// And, under a name no app has, the event socket's sign-ins that
    /// could not be made ([`THE_SOCKETS_SIGN_IN`]).
    failed_subs: HashMap<String, Failed>,
    /// THE SUBSCRIPTIONS THAT ARE HELD ([`Driver::held_now`]), by the
    /// number of the plugin's call, which stays open: the call as it was
    /// made, to be made again when a moment passes it on
    /// ([`Driver::pass_on`]), and with it how its service takes a query
    /// where the host had asked that for this call already (the door is
    /// asked once for a call). One its plugin lets go of is dropped.
    held: BTreeMap<u64, (HostCall, Option<crate::pql::Door>)>,
    /// The held call that is being passed on now: it is not held again
    /// for what held it.
    passing: Option<u64>,
    /// THE SUBSCRIPTIONS THAT WERE HELD, ARE PASSED ON AND ARE NOT ANSWERED
    /// YET (the plugin's call, and its app): from the moment that passed
    /// one on until the node's answer to it. Nothing of the app is
    /// followed until then ([`Driver::said_to`]). The browser host's
    /// `passedOn`.
    passed_on: BTreeMap<u64, String>,
    /// How often the running modules are compared with what their apps
    /// have now (`PSICL_MODULE_CHECK_MS`; default a minute), when that was
    /// last done, and whether it is being done.
    module_check: Duration,
    last_module_check: Instant,
    checking_modules: bool,
    /// The network no longer takes this client's key for the signed-in
    /// account (it was replaced): every terminal there is was told
    /// (`Terminal::key_replaced`), and one that comes later is.
    key_was_replaced: bool,
    /// The network no longer takes this session's sign-in and the host
    /// could not renew it: every terminal there is was told
    /// (`Terminal::sign_in_not_taken`), and one that comes later is.
    sign_in_was_not_taken: bool,
    /// The quiet renewal of the session's sign-in, between its steps.
    renewal: renewal::Renewal,
    /// Another interactive psicl of this user on this home has the
    /// user's lock: this one is a second, separate view (a broker and
    /// plugin instances of its own), and its title bar says so.
    pub second_view: bool,
    /// The user's lock, held while this session lasts.
    broker_lock: Option<std::fs::File>,
    /// The home's session as this process knows it: WHICH SIGN-IN it was
    /// when this session began ([`crate::config::WhichSignIn`]), and the
    /// token the home's file held for it when it was last looked at. None:
    /// this process does not look at it (nobody sits at it), or it found
    /// it changed.
    session_seen: Option<(crate::config::WhichSignIn, Option<String>)>,
    /// ANOTHER PROCESS CHANGED THE HOME'S SESSION, as this one found when
    /// it looked ([`Driver::look_at_session`]): what the home says now,
    /// and how a terminal would go on, in words. It stays: nothing is
    /// signed for a session that is over. And whether the terminals were
    /// told of it ([`Driver::session_moved`]).
    session_over: Option<(String, String)>,
    session_over_said: bool,
    /// THE NETWORK BESIDE THE HOME'S OWN THAT THIS DRIVER'S SESSION IS ON:
    /// its address, as whoever made the driver for that session said
    /// ([`Driver::session_beside`]). Its sign-in is kept in that network's
    /// file of the home ([`crate::networks`]), and the home's own session
    /// file is none of its ([`renewal`]). None: the session is the home's
    /// own.
    beside: Option<String>,
    /// The last transaction of this session that was applied: its block
    /// where the node named it, and what this session reads from since.
    pub last_applied: Option<LastApplied>,
    /// The highest block the node told this client of on the event
    /// socket: see `push_after`.
    told_of: u32,
    /// For tests (`PSICL_BREAK_QUERY=<service>:<n>`): the next `n`
    /// subscriptions of that service are sent with a query its service
    /// does not answer.
    break_queries: HashMap<String, u32>,
    /// For tests (`PSICL_BREAK_QUERY=<service>:<n>:compiled`): the answer
    /// to such a query is still read with what the plugin's own query was
    /// compiled with, which cannot read it (as a service answers that has
    /// other definitions than the schema held).
    break_compiled: bool,
    pub connection: Connection,
    /// The event socket said that ITS PAUSE IS OVER AND A CONNECTION IS
    /// BEING MADE (`events::Event::Connects`), and has said no state
    /// since: while `connection` is still the word of the connection that
    /// ended, one is on its way ([`Driver::the_socket_comes`]).
    connects: bool,
    /// THE COMMAND OF THIS RUN THAT WAITS FOR ITS PLUGIN NOW
    /// ([`Driver::command_begins`]). One at a time: its call has the
    /// driver while it waits. None: no command waits (always so in a
    /// process whose apps have views).
    command: Option<Waits>,
    /// The transactions that were sent while the command of this run ran,
    /// and what became of each ([`SentMeanwhile`], [`Driver::known`]).
    sent_meanwhile: SentMeanwhile,
    /// Whether THIS RUN IS A SESSION: commands come one after another in
    /// it (each begins with [`Driver::new_command`]), so what is held
    /// when one ends is still held for the next. False in a run of one
    /// command, which ends with it.
    in_a_session: bool,
    pub head: Option<Head>,
    tables: HashMap<String, Tables>,
    /// The files the user chose, by app: what a plugin may read or write
    /// ([`crate::files`]). The session's: gone with it.
    grants: crate::files::Grants,
    /// Transactions that wait for the user, the passphrase or the head
    /// the node is asked for once they have both.
    /// Each with the terminal it is asked of: the one whose view asked for
    /// it ([`Driver::view_that_asked`]), or, for one no view asked for that
    /// is sent in the background ([`Driver::in_background`]), a terminal
    /// that has the app's view open. The last member says which: `Some`
    /// is one SENT IN THE BACKGROUND, for which nobody is asked anything,
    /// its key's passphrase included, and holds THE APP'S WORDS for it (what
    /// its plugin gave `submit_under`), which the person is told when it has
    /// been sent ([`Driver::acted`]). After it: WHICH OF THE ACTIONS THE
    /// SUBMITTING PLUGIN ITSELF ADDED, by their positions (the broker's
    /// word, `Submit::own`; none: it did not say), which is what the
    /// plugin is handed answers by when the node has applied it
    /// ([`OwnActions`]).
    waiting: HashMap<
        u64,
        (
            Option<SeatId>,
            String,
            Vec<psibase::Action>,
            Vec<Evidence>,
            Option<String>,
            Option<Vec<u32>>,
        ),
    >,
    /// TRANSACTIONS SENT IN THE BACKGROUND WHOSE ANSWER IS NOT KNOWN YET:
    /// signed and handed to the node (`push`), by the broker's number of
    /// the call, each with the terminal it was signed for, its app, and the
    /// app's words. The person is told of each ONCE: when its answer comes
    /// ([`Driver::transaction_ended`]), or when this run ends first
    /// ([`Driver::run_ended`]).
    acting: HashMap<u64, (Option<SeatId>, String, String)>,
    /// Where a line for a person at a terminal WITH NO SCREEN goes (a
    /// command's run: `psicl <app> <command>`, `call`, `session`): this
    /// process's error stream, behind `psicl: `. A test has its own.
    pub(crate) to_error_stream: Box<dyn FnMut(&str) + Send>,
    /// The stored spellings of accounts this session has read, KEPT APART
    /// FOR EACH ASKING APP ([`names::Directory`] says why): what answers a
    /// plugin's `account_names` without a request.
    pub(crate) names: names::Directory,
    /// The `account_names` and `account_of` that wait for the node, by the
    /// host call each answers.
    pub(crate) naming: HashMap<u64, Naming>,
    /// Since when (on this driver's clock, [`Driver::now`]) a question is
    /// open on ANY terminal and the broker has not been told of the time
    /// yet, and the time spent on questions that it has not been told of.
    /// The pause is the process's, and it is a pause of WAITS only: one
    /// terminal's open question stops the time a module has to answer
    /// another (and the fuel app's), on every terminal. What EXPIRES (a
    /// request that waits for a decision in a presented view: the life of
    /// what was offered) runs on real time whatever any terminal shows:
    /// the broker does not move it (`Broker::expire`), and this driver
    /// tells the broker the time also while a question is open.
    question_since: Option<u64>,
    paused_ms: u64,
    /// For tests: how far this driver's clock is ahead of the system's.
    ahead_ms: u64,
    /// The terminals this driver serves, and what is each one's own. A
    /// psicl with a broker of its own has one, 0, from the start (also
    /// `psicl call`, which has no screen: its settings are kept there); a
    /// broker process has one per attached terminal and none between.
    terminals: HashMap<SeatId, Terminal>,
    /// What is read for a terminal that is not there: nothing.
    nobody: Terminal,
    /// How often this session asked the node for the head a transaction
    /// is signed against ([`Driver::ask_head`]): once for each signing,
    /// when the person's yes and the key's passphrase are had. For the
    /// curious, and for tests.
    pub heads_asked: u64,
    /// A broker process: the views are run by this process OUTSIDE the
    /// broker, an instance per terminal ([`crate::views`]). None: a psicl
    /// with a broker of its own, whose one terminal's views are the
    /// broker's members (`add_view`).
    views: Option<Views>,
    /// The apps whose plugin's events are also handed outside the broker.
    listened: std::collections::HashSet<String>,
    /// With a broker of its own: the apps whose VIEW THIS RUN STANDS IN
    /// FOR ([`Driver::stand_in`]): `psicl <app> <command>`, `psicl call`
    /// and `psicl session` make the requests the app's view would, with no
    /// view module. For such an app "a view of the app is open" holds for
    /// as long as the command runs ([`Driver::view_open`]).
    stands_in: std::collections::HashSet<String>,
    /// THE WAKES (`wake_at`; [`crate::background`]): for an app, the one
    /// that is pending.
    plugin_wakes: HashMap<String, PluginWake>,
    plugin_wake_turn: u64,
}

/// An app's pending wake: the plugin's call it answers, the time on this
/// driver's clock (ms), which of the driver's wakes it is, and its timer.
struct PluginWake {
    call: u64,
    at_ms: u64,
    turn: u64,
    timer: tokio::task::AbortHandle,
}

/// How a transaction is refused that reached the key after another
/// process changed the home's session (`what`: what the home says now).
pub(crate) fn session_is_over(what: &str) -> String {
    failure(
        kind::HOST,
        format!("{what}: nothing is signed for the session that is over"),
    )
}

/// How a `background_ask` ends whose question was never answered.
const ASK_ENDED: &str =
    "background_ask: the request this was asked in ended before the person answered";

/// THE ONE SENTENCE for what is not put before a person because `app`
/// has its most waiting at the terminal: a question more than
/// [`MOST_ASKED`] ([`Driver::not_asked`]), and a call more than
/// [`MOST_JOINED`] on the app's one question whether it may send unasked.
/// It names the app as the terminal names it to a person. Its words are
/// made here and nowhere else.
fn not_asked_words(app: &str) -> String {
    let app = psibase_client_plugin::apps::name_of(app);
    format!("too many questions from {app} are waiting to be answered here; this one was not asked")
}

/// THE BROKER'S LOADER: an app's client plugin from the app's site (`apps`),
/// started. It fetches as `apps` does, by the token the holder has and as
/// whoever the driver said asks ([`Apps::asked_by_nobody`]), and renews
/// nothing: a file refused for the sign-in is not the driver's road of a
/// refused file here (`driver/renewal.rs`).
///
/// A FETCH THAT GOT NO ANSWER ABOUT THE FILE IS MARKED "NOT NOW"
/// ([`crate::node::no_answer_about_the_file`], [`psibase_broker::not_now`]):
/// the broker then knows that the app was not found to have no plugin, and
/// asks for its fuel app's again at the next transaction. The words of the
/// error are what they were.
fn loads(apps: Apps) -> psibase_broker::broker::Loader {
    Box::new(move |service| {
        let plugin = apps.plugin(service).map_err(|error| {
            match crate::node::no_answer_about_the_file(&error) {
                true => psibase_broker::not_now(error),
                false => error,
            }
        })?;
        Ok(Box::new(plugin.start()?) as Box<dyn psibase_broker::ModuleIo>)
    })
}

impl Driver {
    /// For a psicl that somebody sits at (`open`, not `call`): takes the
    /// user's lock on this home, or learns that another has it; and notes
    /// the home's session, to notice when another process changes it.
    pub fn attend(&mut self) {
        self.note_session();
        if self.user.is_empty() {
            return;
        }
        let Some(dir) = self
            .home
            .tables(&self.chain, &self.user, "x")
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf())
        else {
            return;
        };
        let opened = std::fs::create_dir_all(&dir).and_then(|_| {
            std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join("broker.lock"))
        });
        let Ok(mut file) = opened else { return };
        match file.try_lock() {
            Ok(()) => {
                use std::io::Write;
                // Who holds it, for whoever looks: the lock itself is the fact.
                let _ = file.set_len(0);
                let _ = writeln!(file, "{}", std::process::id());
                self.broker_lock = Some(file);
            }
            Err(_) => {
                self.second_view = true;
                crate::dev_log(&format!(
                    "another psicl of {} has this home's lock: this is a second, separate view",
                    self.user
                ));
            }
        }
    }

    /// Notes the home's session as it is now, to notice when another
    /// process changes it ([`Driver::session_moved`]).
    pub fn note_session(&mut self) {
        let session = crate::config::Session::load(&self.home);
        self.session_seen = Some((session.which_sign_in(), session.token));
    }

    /// THIS DRIVER'S SESSION IS THE ONE BESIDE THE HOME'S OWN ON THE
    /// NETWORK AT `address` ([`crate::networks`]): said by whoever makes
    /// the driver for that session, before anything is sent with it. From
    /// then on what is kept of its sign-in is kept in that network's file
    /// of the home, and the home's own session file is neither read nor
    /// written for it ([`renewal`]).
    pub fn session_beside(&mut self, address: &str) {
        self.beside = Some(address.to_string());
    }

    /// A terminal attaches (a broker process): from now on `seat` is one
    /// of this driver's terminals, with what its person gave beforehand.
    /// `kept`: what it lent of the passphrases psicl keeps.
    pub fn attach(
        &mut self,
        seat: SeatId,
        unattended: Option<Unattended>,
        passphrase: Option<String>,
        kept: crate::keep::Kept,
        at_least: u32,
    ) {
        let terminal = Terminal {
            unattended,
            passphrase,
            kept,
            at_least,
            key_replaced: self.key_was_replaced,
            sign_in_not_taken: self.sign_in_was_not_taken,
            ..Terminal::default()
        };
        self.terminals.insert(seat, terminal);
    }

    /// What is `seat`'s own. (A terminal that is not there: an empty one,
    /// which nobody reads.)
    pub fn terminal(&mut self, seat: SeatId) -> &mut Terminal {
        if !self.terminals.contains_key(&seat) {
            self.nobody = Terminal::default();
            return &mut self.nobody;
        }
        self.terminals.get_mut(&seat).unwrap()
    }

    pub fn term(&self, seat: SeatId) -> &Terminal {
        self.terminals.get(&seat).unwrap_or(&self.nobody)
    }

    /// The terminals there are, in the order they came.
    pub fn seats(&self) -> Vec<SeatId> {
        let mut seats: Vec<SeatId> = self.terminals.keys().copied().collect();
        seats.sort_unstable();
        seats
    }

    /// WHOSE a host call is: the terminal whose view made the request at
    /// the root of it. In a broker process that is what [`Views`] kept for
    /// the broker's number of that request, and none where there is none
    /// (a plugin acted of its own accord, on an event or a timer; or the
    /// terminal has left). WITH A BROKER OF ITS OWN IT IS THE ONE TERMINAL,
    /// 0, WHATEVER THE ROOT: there is no second record of the views'
    /// requests, and `root` 0 is answered like any other. That is right
    /// for the block a read is answered at (`floor`, `at_least_of`: one
    /// person's `--at-least-block`, whichever plugin reads and why). WHO
    /// ASKED is another matter, and what is put before a person or taken
    /// from what a person gave goes by that: [`Driver::terminal_that_asked`]
    /// (`view_that_asked`, `own_view_asking` and `outside` look at the
    /// root themselves, first).
    fn whose(&self, root: u64) -> Option<SeatId> {
        match &self.views {
            Some(views) => views
                .seat_of(root)
                .filter(|seat| self.terminals.contains_key(seat)),
            None => self.terminals.contains_key(&0).then_some(0),
        }
    }

    /// THE TERMINAL THAT ASKED: the one whose view made the request, still
    /// open, that a plugin's host call serves. NONE WHERE NO REQUEST IS
    /// SERVED (`root` 0: the plugin acts of its own accord, on an event or
    /// a timer, or answers another plugin that does), in a broker process
    /// and with a broker of its own alike. What is nobody's is never put
    /// before whoever happens to sit there: an app's view is not brought
    /// to the front; a plugin's question is refused as the host's own
    /// ([`no_terminal`]) and not answered by `--yes`, which is a person's
    /// word for what THEY ask for; no chooser of files comes up, and the
    /// files a person named on the command line are not handed over.
    fn terminal_that_asked(&self, root: u64) -> Option<SeatId> {
        if root == 0 {
            return None;
        }
        self.whose(root)
    }

    /// THE VIEW A TRANSACTION IS SIGNED FOR: the terminal whose view's own
    /// request, still open, is at the root of the chain of requests the
    /// broker says the transaction belongs to (`HostCall::root`). Or why
    /// there is none, in a sentence: THEN NOTHING IS SIGNED, asked about or
    /// not, under a standing permission or with other plugins' word. The
    /// same rule as the browser host's (`pageThatAsked`, host.ts), and the
    /// same as `outside` keeps here.
    ///
    /// What this host can tell:
    ///   - `root` 0: the broker found no open request of a view at the
    ///     root when the plugin submitted. The plugin acted of its own
    ///     accord (an event, a timer, its login), or the view's request it
    ///     once served has ended since: the two are not told apart;
    ///   - a broker process keeps ITS OWN record of which terminal's view
    ///     made which request ([`Views`]): a `root` that is no longer in it
    ///     (answered, let go of, its view or terminal gone while the
    ///     transaction waited, say for the fuel app) is refused, and so is
    ///     one whose view is of another app than the broker names as the
    ///     origin;
    ///   - with a broker of its own the views are the broker's members and
    ///     `root` is the view's own number: there is no second record, and
    ///     a `root` that is not 0 is taken on the broker's word.
    ///
    /// `root` and `origin` are the record's (`SubmitCall::root`,
    /// `SubmitCall::origin`): the origin is a NUMBER, and the app of the
    /// view that asked, which this process's own record holds by name, is
    /// compared with it as a number.
    fn view_that_asked(
        &self,
        root: u64,
        origin: AccountNumber,
    ) -> std::result::Result<SeatId, String> {
        let none = || crate::background::NO_VIEW_ASKED.to_string();
        if root == 0 {
            return Err(none());
        }
        let Some(views) = &self.views else {
            return self.whose(root).ok_or_else(none);
        };
        match views.asked_by(root) {
            Some((seat, app)) if self.terminals.contains_key(&seat) => {
                if account_said(app) != Some(origin) {
                    return Err(format!(
                        "a view of {app} asked, and the transaction is said to start at {origin}"
                    ));
                }
                Ok(seat)
            }
            _ => Err(
                "the request of a view that this transaction answers is no longer open".to_string(),
            ),
        }
    }

    // -----------------------------------------------------------------
    // Sending in the background ([`crate::background`];
    // packages/user/Supervisor/BACKGROUND-SEND.md is the rule)

    /// This run's own command makes the requests `app`'s view would
    /// (`crate::reflect`): from now on it stands in for that view.
    pub fn stand_in(&mut self, app: &str) {
        self.stands_in.insert(app.to_string());
    }

    /// A VIEW OF `app` THAT IS OPEN at a terminal of this run: the terminal
    /// (the first there is). None: no view of the app is open here.
    ///   - a broker process: a terminal that is attached and has the app's
    ///     view running, by this process's own record ([`Views`]);
    ///   - a psicl with a broker of its own: its one terminal, 0, where the
    ///     app's view is a member of the broker, or this run's command
    ///     stands in for it ([`Driver::stand_in`]: the person's own command
    ///     for the app, for as long as it runs).
    fn view_open(&self, app: &str) -> Option<SeatId> {
        match &self.views {
            Some(views) => self.seats().into_iter().find(|seat| views.has(*seat, app)),
            None => (self.terminals.contains_key(&0)
                && (self
                    .broker
                    .has(&psibase_client_plugin::envelope::view_address(app))
                    || self.stands_in.contains(app)))
            .then_some(0),
        }
    }

    /// A TRANSACTION NO VIEW ASKED FOR (`root` 0: its plugin acts of its own
    /// accord, from an event, a timer, a wake): whether it is one that is
    /// SENT IN THE BACKGROUND, and then the terminal it is signed for; or
    /// WHICH CONDITION FAILED, in the sentence a plugin is told after "no
    /// view asked for this transaction: ". The rule every host keeps, on
    /// the broker's own members of the record (no plugin can set any of
    /// them but the words):
    ///   - not `confirm`: a plain `submit` nobody's view asked for comes
    ///     with it, and nobody is asked here;
    ///   - no `joined`, no evidence;
    ///   - `under` is the plugin's own app: the plugin sent it by
    ///     `submit_under` and built every action itself;
    ///   - `from` and `origin` are that app too: its own plugin, on a chain
    ///     of requests its own plugin started;
    ///   - `fuel` is 0. NO FUEL IS BOUGHT IN THE BACKGROUND: the broker's
    ///     fuel prefix is the first `fuel` actions of what is handed here
    ///     and would be signed with the rest, so one with a prefix is
    ///     refused whole, before the switch is read or anything is packed;
    ///   - `permission`: the plugin's words for it (what it gave
    ///     `submit_under`), plain, at most `WORDS_MAX` characters;
    /// on what this host knows itself:
    ///   - A VIEW OF THE APP IS OPEN at a terminal of this run
    ///     ([`Driver::view_open`]): the transaction is THAT terminal's, as
    ///     its own would be (what its person gave beforehand opens the
    ///     key; nobody is asked anything, see [`Driver::approved`]). It is
    ///     also WHERE THE PERSON IS TOLD of it ([`Driver::acted`]): the
    ///     browser's condition that the person can be told of what is sent
    ///     holds here by this one;
    ///   - somebody is signed in, and THE SWITCH is on for (this network,
    ///     that account, the app), read now from the person's own file;
    /// and on the actions about to be signed:
    ///   - the app is not an account-control service
    ///     (`psibase_broker::broker::guarded`);
    ///   - every action is the app's OWN service's, or a service's whose
    ///     front the app is (`owner_of`).
    /// A script's `--yes` is not asked about and changes nothing: the
    /// switch alone decides, attended or not. This host has no role in
    /// use, and publishes nothing with a transaction (`app_publish`): the
    /// browser's conditions about those hold here by themselves.
    ///
    /// EVERY ONE OF THE BROKER'S WORDS IS READ FROM THE RECORD (`said`, the
    /// call's packed `SubmitCall`), and every account in them is compared
    /// AS A NUMBER. `call` gives the app's NAME, for the sentences and for
    /// what this host keeps by an app's name (its open views, the switch),
    /// and the ADDRESS of the module that asked.
    fn in_background(
        &self,
        call: &HostCall,
        said: &SubmitCall,
    ) -> std::result::Result<SeatId, String> {
        use crate::background::{switch_off, words_fault, Switches, NEEDS_FUEL, WORDS_MAX};
        let app = call.app.as_str();
        if said.confirm {
            return Err(format!("{app}'s plugin sent it with `submit`, which would have the person asked: in the background a plugin sends with `submit_under`, with words that say what it is"));
        }
        if !said.joined.is_empty() {
            return Err(
                "a transaction several apps' plugins built is not sent in the background"
                    .to_string(),
            );
        }
        if said
            .submit
            .evidence
            .as_ref()
            .is_some_and(|evidence| !evidence.is_empty())
        {
            return Err("a transaction with evidence is not sent in the background".to_string());
        }
        if said.under != Some(said.app) {
            return Err(format!("it is not {app}'s own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under`"));
        }
        // (WHICH MODULE asked is an address, and the call's: the app's
        // plugin's is the app's name. The record's `from` is the app's
        // number for its view and for its plugin alike.)
        if call.from != app || said.from != said.app || said.origin != said.app {
            return Err(format!(
                "{} started this: in the background an app sends only what its own plugin started",
                call.origin
            ));
        }
        if said.fuel != 0 {
            return Err(NEEDS_FUEL.to_string());
        }
        if let Some(fault) = words_fault(said.permission.as_deref().unwrap_or_default(), WORDS_MAX)
        {
            return Err(format!("the words it is sent under: {fault}"));
        }
        let Some(seat) = self.view_open(app) else {
            return Err(format!("no view of {app} is open"));
        };
        if self.user.is_empty() {
            return Err("nobody is signed in".to_string());
        }
        if !Switches::of(&self.home, &self.chain, &self.user).on(app) {
            return Err(switch_off(app, &self.user));
        }
        if psibase_broker::broker::guarded(said.app) {
            return Err(format!("an action of {app} is sent from its own view with the person there, never in the background"));
        }
        if said
            .submit
            .actions
            .iter()
            .any(|action| psibase_broker::broker::owner_of(action.service) != said.app)
        {
            return Err(format!(
                "an action of another service is not sent in the background for {app}"
            ));
        }
        Ok(seat)
    }

    /// The terminal whose view of the plugin's OWN app made the request,
    /// still open, that the plugin serves directly when it makes `call`.
    /// None: the plugin acts of its own accord, serves another app's
    /// plugin, or the request has ended. (A psicl with a broker of its own
    /// has no second record of its views' requests: there it is the
    /// broker's word, as for a transaction.)
    fn own_view_asking(&self, call: &HostCall) -> Option<SeatId> {
        if call.asker != Asker::OwnView
            || call.from != call.app
            || call.origin != call.app
            || call.root == 0
        {
            return None;
        }
        match &self.views {
            Some(views) => views
                .asked_by(call.root)
                .filter(|(_, app)| *app == call.app)
                .map(|(seat, _)| seat),
            None => self.whose(call.root),
        }
    }

    /// Whether the view's request `root`, in which the plugin's call `call`
    /// was made, is still open, as far as this host can tell: the plugin
    /// still waits for the call, and, in a broker process, the view's
    /// request is still on this process's own record.
    fn asked_in_open(&self, call: u64, root: u64) -> bool {
        self.broker.is_open(call)
            && self
                .views
                .as_ref()
                .is_none_or(|views| views.asked_by(root).is_some())
    }

    /// `app`'s wake for `at_ms` on this driver's clock, for the plugin's
    /// call `call`: answered now if the time has come, else a timer is set
    /// for what is left. The timer only says "look at the clock"
    /// ([`Driver::wake_due`]): nothing is answered before the time.
    fn set_wake(&mut self, app: &str, call: u64, at_ms: u64) {
        let left = at_ms.saturating_sub(self.now());
        if left == 0 {
            return self.broker.host_reply(call, OK, vec![]);
        }
        self.plugin_wake_turn += 1;
        let (turn, tx, woken) = (self.plugin_wake_turn, self.tx.clone(), app.to_string());
        let timer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(left)).await;
            let _ = tx.send(Msg::PluginWake { app: woken, turn });
        });
        self.plugin_wakes.insert(
            app.to_string(),
            PluginWake {
                call,
                at_ms,
                turn,
                timer: timer.abort_handle(),
            },
        );
    }

    /// The timer of `app`'s wake came, if it is still the one it waits
    /// for: the clock is read, and what is left (a timer may come early)
    /// is waited for again.
    fn wake_due(&mut self, app: &str, turn: u64) {
        let Some(wake) = self.plugin_wakes.get(app).filter(|wake| wake.turn == turn) else {
            return;
        };
        let (call, at_ms) = (wake.call, wake.at_ms);
        self.plugin_wakes.remove(app);
        self.set_wake(app, call, at_ms);
    }

    /// The app's pending wake, if it has one, ends with `why`.
    fn wake_over(&mut self, app: &str, why: &str) {
        if let Some(wake) = self.plugin_wakes.remove(app) {
            wake.timer.abort();
            self.broker
                .host_fail(wake.call, &failure(kind::HOST, format!("wake_at: {why}")));
        }
    }

    /// What of sending in the background is over by itself, looked at
    /// whenever the modules have settled (never on a timer): a wake whose
    /// app has no view open any more, and a question's call whose view's
    /// request has ended ([`ASK_ENDED`]; a question nobody waits for is
    /// taken down, and NOTHING IS KEPT). Whether anything ended.
    fn background_over(&mut self) -> bool {
        let mut moved = false;
        let closed: Vec<String> = self
            .plugin_wakes
            .keys()
            .filter(|app| self.view_open(app).is_none())
            .cloned()
            .collect();
        for app in closed {
            self.wake_over(&app, &format!("the last view of {app} closed"));
            moved = true;
        }
        let ended: Vec<u64> = self
            .terminals
            .values()
            .flat_map(|terminal| terminal.questions.iter())
            .filter_map(|question| match &question.kind {
                QuestionKind::Background { waiting, .. } => Some(waiting),
                _ => None,
            })
            .flatten()
            .filter(|(call, root, _)| !self.asked_in_open(*call, *root))
            .map(|(call, _, _)| *call)
            .collect();
        if ended.is_empty() {
            return moved;
        }
        for terminal in self.terminals.values_mut() {
            terminal
                .questions
                .retain_mut(|question| match &mut question.kind {
                    QuestionKind::Background { waiting, .. } => {
                        waiting.retain(|(call, _, _)| !ended.contains(call));
                        !waiting.is_empty()
                    }
                    _ => true,
                });
        }
        self.question_taken_down();
        for call in ended {
            self.broker.host_fail(call, &failure(kind::HOST, ASK_ENDED));
        }
        true
    }

    /// How a question of `seat`'s is answered without asking. None: it is
    /// asked. Nobody's terminal: nobody is there, and nothing is approved.
    fn unattended_of(&self, seat: Option<SeatId>) -> Option<Unattended> {
        match seat.and_then(|seat| self.terminals.get(&seat)) {
            Some(terminal) => terminal.unattended.clone(),
            None => Some(Unattended { approve: false }),
        }
    }

    fn at_least_of(&self, seat: Option<SeatId>) -> u32 {
        seat.and_then(|seat| self.terminals.get(&seat))
            .map_or(0, |terminal| terminal.at_least)
    }

    /// WHAT BECAME OF THE TRANSACTION OF CALL `id` is handed to the plugin
    /// that sent it: the packed `host::Applied` the node's answer made
    /// ([`outcome_of`]), or why it was not applied.
    ///   - APPLIED: by the one door every host answers a transaction by
    ///     (`Broker::host_applied`), which reads the record strictly. What
    ///     it does not take it tells the plugin itself, in its own words,
    ///     and they are written to the developer's log here;
    ///   - not applied: an error, as any host call's is ([`Driver::done`]).
    /// One that was SENT IN THE BACKGROUND has its person told first, once
    /// ([`Driver::acted`]): its answer is known now, or that none will come.
    fn transaction_ended(&mut self, id: u64, result: Result<Vec<u8>>) {
        if let Some((seat, app, words)) = self.acting.remove(&id) {
            use crate::background::Acted;
            let outcome = match &result {
                Ok(_) => Acted::Applied,
                Err(error)
                    if psibase_client_plugin::failure_parts(&format!("{error:#}")).0
                        == kind::UNKNOWN_OUTCOME =>
                {
                    Acted::NoAnswer
                }
                Err(_) => Acted::NotApplied,
            };
            self.acted(seat, &app, &words, outcome);
        }
        match result {
            Ok(applied) => {
                if let Err(why) = self.broker.host_applied(id, applied) {
                    crate::dev_log(&format!(
                        "the answer to the transaction of call {id} was not taken: {why}"
                    ));
                }
            }
            Err(error) => self.done(id, Err(error)),
        }
    }

    /// The answer to the host call `id`, from the network, is handed to
    /// the module that asked. (A transaction's:
    /// [`Driver::transaction_ended`].)
    fn done(&mut self, id: u64, result: Result<Vec<u8>>) {
        match result {
            Ok(body) => self.broker.host_reply(id, OK, body),
            Err(error) => {
                let text = format!("{error:#}");
                // The account's key was replaced: the session cannot
                // act any more. The terminal says so and leads to
                // signing in again (see `key_replaced`).
                if psibase_client_plugin::failure_parts(&text).0 == kind::KEY_REPLACED {
                    self.key_replaced();
                }
                self.broker.host_fail(id, &text)
            }
        }
    }

    /// AN APP SENT A TRANSACTION IN THE BACKGROUND, and what became of it is
    /// known: THE PERSON IS TOLD, in psicl's own sentence
    /// ([`crate::background::Told`]: the app, applied or refused; and the
    /// app's words for it, set apart as the app's).
    ///   - WHO: the terminal it was signed for (the one whose open view of
    ///     the app let it through, `in_background`). That terminal gone
    ///     since: every terminal that is attached now. None is: nobody is
    ///     here to be told, and the developer's log has the line.
    ///   - WHERE: a terminal with a screen has it on its bars, in psicl's
    ///     colour, until its person lets it go (`tui.rs` takes it from
    ///     `Terminal::acted`); a terminal with no screen (a command's run)
    ///     as one line on its error stream, at once.
    /// Called ONCE for a transaction: by [`Driver::transaction_ended`] for
    /// what `acting` held, or by [`Driver::run_ended`].
    fn acted(
        &mut self,
        seat: Option<SeatId>,
        app: &str,
        words: &str,
        outcome: crate::background::Acted,
    ) {
        let told = crate::background::Told::of(app, outcome, words);
        crate::dev_log(&told.line());
        let seats = match seat.filter(|seat| self.terminals.contains_key(seat)) {
            Some(seat) => vec![seat],
            None => self.seats(),
        };
        for seat in seats {
            if self.term(seat).can_present {
                self.terminal(seat).acted.push_back(told.clone());
            } else {
                (self.to_error_stream)(&told.line());
            }
        }
    }

    /// THIS RUN IS OVER (a command's: `psicl <app> <command>`, `call`,
    /// `session`). A transaction that was sent in the background and that
    /// the network has not answered yet will have no answer here: the
    /// person is told so now, once for each (the oldest first). Nothing is
    /// waited for.
    pub fn run_ended(&mut self) {
        let mut unanswered: Vec<_> = self.acting.drain().collect();
        unanswered.sort_by_key(|(id, _)| *id);
        for (_, (seat, app, words)) in unanswered {
            self.acted(seat, &app, &words, crate::background::Acted::RunEnded);
        }
    }

    /// The network no longer takes this client's key: said to every
    /// terminal, and to those that come.
    fn key_replaced(&mut self) {
        self.key_was_replaced = true;
        for terminal in self.terminals.values_mut() {
            terminal.key_replaced = true;
        }
    }

    /// The terminal `seat` has gone (the broker process goes on without
    /// it): what was the terminal's is over. Its open questions are
    /// refused as the host's own (nobody answered them: [`no_terminal`]),
    /// the presentations it had not acted on are ended, its views
    /// are dropped. The other terminals, the plugins, their subscriptions
    /// and their tables stay.
    ///
    /// THE TERMINAL IS OUT BEFORE ITS QUESTIONS ARE DECIDED, and no turn
    /// is carried in between. A plugin that asks again the moment its
    /// question ends finds no terminal: it is refused at once as nobody's,
    /// in the words a question of a terminal that left is refused in, and
    /// the leaving ends after one burst ([`Driver::settle`]) however often
    /// the plugin asks. (Decided with the terminal still there, each new
    /// question is put before it and decided in its turn, and the leaving
    /// lasts as long as the plugin goes on asking: every other terminal
    /// of the process waits for it.)
    pub fn detach(&mut self, seat: SeatId) {
        if let Some(mut terminal) = self.terminals.remove(&seat) {
            // What it gave for its connection goes with it: no other
            // terminal, and no later one, has it.
            gone_with_the_terminal(&mut terminal.passphrase, &mut terminal.kept);
            // (Its questions are down with it: where no other terminal
            // has one open, the time one was open is counted now.)
            self.question_taken_down();
            for question in terminal.questions {
                self.decide(Some(seat), question, Answer::Gone);
            }
            for presentation in terminal.presentations {
                self.presentation_undecided(&presentation.app, &presentation.request);
            }
        }
        // Its views, where this process runs them, are over with it.
        if let Some(views) = self.views.as_mut() {
            views.end_seat(seat);
        }
        self.settle();
    }

    /// A PRESENTATION ENDS WITH NOTHING DECIDED, FOR EVERY TERMINAL: the
    /// one door for it in this client. (The view could not be shown, or
    /// its person left it, or it was queued and the home key or the
    /// terminal's leaving ended it, or its `present` was refused.)
    ///
    /// THE BROKER HAS ONE RECORD FOR A REQUEST OF AN APP, whichever
    /// terminal's view asked and however many askings wait for it: ended
    /// here, every one of them is answered with its plugin's refusal as
    /// it was (the broker's `presentation_undecided`). So no terminal is
    /// left with it ([`Driver::presentation_over`]): IT LEAVES EVERY
    /// TERMINAL'S QUEUE, and a terminal whose turn took it is told that
    /// it ended: the one that shows a view for it leaves that view at
    /// its next turn, and its person is where they were.
    pub fn presentation_undecided(&mut self, app: &str, request: &str) {
        self.broker.presentation_undecided(app, request);
        self.presentation_over(app, request);
    }

    /// THE TERMINAL `seat` TAKES WHAT IS QUEUED FOR IT: the one way its
    /// turn has its queue. WHAT IT TAKES IS NOTED, each request once
    /// ([`Terminal::taken`]): from here on the terminal holds the
    /// request (it shows a view for it, or comes to it in this turn),
    /// and the request's end is kept for it
    /// ([`Driver::presentation_over`]).
    pub fn take_presentations(&mut self, seat: SeatId) -> VecDeque<Presentation> {
        let terminal = self.terminal(seat);
        let queued = std::mem::take(&mut terminal.presentations);
        for taken in &queued {
            let pair = (taken.app.clone(), taken.request.clone());
            terminal.taken.insert(pair);
        }
        queued
    }

    /// THE PRESENTATION OF A REQUEST IS OVER, FOR EVERY TERMINAL: decided
    /// (its plugin's `dismiss`), or ended with nothing decided
    /// ([`Driver::presentation_undecided`]). ONE RULE FOR BOTH.
    ///
    /// IT LEAVES EVERY TERMINAL'S QUEUE: a request that is over is not
    /// brought up. (Brought up, it took the place of the one the person
    /// was deciding, which was ended undecided for it.)
    ///
    /// ITS END IS KEPT ONLY FOR A TERMINAL THAT HOLDS THE REQUEST
    /// ([`Terminal::taken`], where it is held no more): its turn took
    /// the request, or the request was presented for it anew while an
    /// end of it still waited there. That terminal acts on the end
    /// where it next comes to it, unless the request is presented for
    /// it anew before ([`Terminal::dismissed`]): it shows a view for
    /// the request and leaves the view, or has the request before it
    /// in the turn that runs and passes over it, or has it queued and
    /// no more and drops the end. For a terminal that had it queued
    /// and did not hold it, or never had it, nothing is kept. A plugin
    /// names its requests, and presents and ends as many as it likes
    /// between two turns of a terminal: what is kept of an end is
    /// bounded by what the terminal holds then (the one request it
    /// shows, and beside it only what is queued for it), however much
    /// a plugin says.
    fn presentation_over(&mut self, app: &str, request: &str) {
        let pair = (app.to_string(), request.to_string());
        for terminal in self.terminals.values_mut() {
            let queue = &mut terminal.presentations;
            queue.retain(|queued| queued.app != app || queued.request != request);
            if terminal.taken.remove(&pair) {
                terminal.dismissed.push_back(Presentation {
                    app: app.to_string(),
                    request: request.to_string(),
                    ..Presentation::default()
                });
            }
        }
    }

    /// THE HOME'S SESSION FILE IS READ HERE, AND ON NO CLOCK: whoever
    /// calls this knows of a reason to look.
    ///
    /// - A broker process was told that the file was written, by its
    ///   writer, over the socket (`brokerd::kind::SESSION`).
    /// - A terminal whose session runs in its own process (`--private`,
    ///   nobody signed in, a second view) has no socket to be told on: it
    ///   looks when a key or a press of the pointer arrives.
    /// - A transaction is about to reach the key ([`Driver::push`]), in
    ///   either.
    /// - A terminal opens and the session's key is about to be tried at
    ///   the node ([`Driver::check_key`]), in either.
    ///
    /// `true`: another process changed the home's session since this one
    /// began. That is found once and stays ([`Driver::session_moved`]
    /// tells the terminals); the file is not read again after it.
    ///
    /// WHAT A CHANGE OF THE SESSION IS: the file says another sign-in than
    /// the one this session began with: another network, account or key,
    /// or ANOTHER NUMBER of the sign-in, which only a person's sign-in
    /// changes ([`crate::config::WhichSignIn`]). THE SAME SIGN-IN WITH
    /// ANOTHER TOKEN IS NO CHANGE: a terminal of the home renewed the
    /// sign-in ([`renewal`]). The new token is taken quietly, as this
    /// client's own where this session is that sign-in, and nothing ends.
    /// Only a CHANGE of the file's token since it was last seen is taken,
    /// so a renewal of this process's own whose write did not reach the
    /// file is not undone by the old token still standing there.
    pub fn look_at_session(&mut self) -> bool {
        let Some((seen, token)) = self.session_seen.as_mut() else {
            return self.session_over.is_some();
        };
        let session = crate::config::Session::load(&self.home);
        let now = session.which_sign_in();
        if now == *seen {
            if session.token != *token {
                *token = session.token.clone();
                let seen = seen.clone();
                if session.token.is_some() && self.is_sign_in_of(&seen) {
                    self.node.token.set(session.token);
                    self.holds_another_token();
                }
            }
            return false;
        }
        let seen = seen.clone();
        let said = match (&now.user, &seen.user) {
            (None, _) => (
                "this home is now signed out (changed in another terminal)".to_string(),
                "signed out".to_string(),
            ),
            (Some(user), was) if Some(user) != was.as_ref() => (
                format!("this home is now signed in as {user} (changed in another terminal)"),
                format!("as {user}"),
            ),
            (Some(user), _) if now.key != seen.key => (
                format!(
                    "{user} signed in again on this home with another key (in another terminal)"
                ),
                format!("as {user}"),
            ),
            (Some(user), _) => (
                format!("{user} signed in again on this home (in another terminal)"),
                format!("as {user}"),
            ),
        };
        self.session_seen = None;
        self.session_over = Some(said);
        true
    }

    /// Another process changed the home's session, as was found when the
    /// file was looked at ([`Driver::look_at_session`]: this reads
    /// nothing): what the home says now, and how a terminal would go on,
    /// in words. Said once. Nothing ends here: the terminal shows it and
    /// the user says when to go on.
    pub fn session_moved(&mut self) -> Option<(String, String)> {
        match (&self.session_over, self.session_over_said) {
            (Some(said), false) => {
                self.session_over_said = true;
                Some(said.clone())
            }
            _ => None,
        }
    }

    /// THE SESSION'S TOKEN HAS ONE HOLDER, AND IT IS `node`'s
    /// ([`crate::node::Held`]): the apps' own way to the node (`apps`,
    /// which fetches an app's files on threads of its own, and is what a
    /// carry's side is made from) is given THAT holder here, whatever it
    /// came with. So a token this driver comes to hold (a quiet renewal,
    /// another terminal's taken at a look) is what each of them sends
    /// next; none keeps a copy.
    ///
    /// AND WHO ASKS FOR AN APP'S FILE IS SAID HERE, ONCE: a driver with no
    /// user says that its apps are asked by nobody
    /// ([`Apps::asked_by_nobody`]). Every road a file is asked for by has
    /// it from here: this driver's own ([`Driver::fetched`]), the broker's
    /// loader ([`loads`]) and the look at what runs ([`Apps::changed`]).
    pub fn new(
        apps: Apps,
        node: Node,
        home: Home,
        user: &str,
        chain: &str,
        key: Option<String>,
    ) -> Driver {
        let mut apps = match user.is_empty() {
            true => apps.asked_by_nobody(),
            false => apps,
        };
        apps.node.token = node.token.clone();
        let (tx, rx) = mpsc::unbounded_channel();
        let mut broker = Broker::new(user, chain);
        broker.set_loader(loads(apps.clone()));
        // Who keeps a payer's fuel up is the chain's to say: no account is
        // named here, and this host reads it from the chain when a
        // transaction first needs it ([`who_bills_of`]). Where the chain
        // names an account, that app's client plugin is asked before
        // every transaction is signed; where it names nobody, nobody is.
        if !user.is_empty() {
            broker.set_host_says_who_bills(true);
        }
        // Which verify services an app's plugin may name in evidence is
        // read from the chain when a transaction first needs it.
        broker.set_host_lists_verifiers(true);
        broker.set_now(now_ms());
        Driver {
            broker,
            apps,
            outside: crate::outside::Client::new(node.authority()).ok(),
            node,
            vault: VaultClient::new(&home),
            home,
            user: user.to_string(),
            chain: chain.to_string(),
            key,
            tx,
            across: Default::default(),
            rx,
            socket: None,
            subs: HashMap::new(),
            next_sub: 0,
            failed_subs: HashMap::new(),
            held: BTreeMap::new(),
            passing: None,
            passed_on: BTreeMap::new(),
            module_check: Duration::from_millis(
                std::env::var("PSICL_MODULE_CHECK_MS")
                    .ok()
                    .and_then(|ms| ms.parse().ok())
                    .unwrap_or(60_000u64)
                    .max(200),
            ),
            last_module_check: Instant::now(),
            checking_modules: false,
            key_was_replaced: false,
            sign_in_was_not_taken: false,
            renewal: Default::default(),
            second_view: false,
            broker_lock: None,
            session_seen: None,
            session_over: None,
            session_over_said: false,
            beside: None,
            last_applied: None,
            told_of: 0,
            break_queries: std::env::var("PSICL_BREAK_QUERY")
                .ok()
                .and_then(|text| {
                    let mut parts = text.split(':');
                    Some((parts.next()?.to_string(), parts.next()?.parse().ok()?))
                })
                .into_iter()
                .collect(),
            break_compiled: std::env::var("PSICL_BREAK_QUERY")
                .map_or(false, |text| text.ends_with(":compiled")),
            // Nothing is subscribed to yet: the event socket says
            // `Connecting` itself when the first subscription opens it.
            connection: Connection::Quiet,
            connects: false,
            command: None,
            sent_meanwhile: SentMeanwhile::default(),
            in_a_session: false,
            head: None,
            tables: HashMap::new(),
            grants: crate::files::Grants::default(),
            waiting: HashMap::new(),
            acting: HashMap::new(),
            to_error_stream: Box::new(|line| eprintln!("psicl: {line}")),
            names: names::Directory::new(),
            naming: HashMap::new(),
            question_since: None,
            paused_ms: 0,
            ahead_ms: 0,
            // This process's own terminal (or, for `psicl call`, what its
            // command line gave): a broker process has none until one attaches.
            terminals: HashMap::from([(
                0,
                Terminal {
                    passphrase: std::env::var("PSICL_PASSPHRASE").ok(),
                    ..Terminal::default()
                },
            )]),
            nobody: Terminal::default(),
            heads_asked: 0,
            views: None,
            listened: std::collections::HashSet::new(),
            stands_in: std::collections::HashSet::new(),
            plugin_wakes: HashMap::new(),
            plugin_wake_turn: 0,
        }
    }

    // -----------------------------------------------------------------
    // Views: the broker's members (a psicl of its own), or run by this
    // process outside the broker, a set per terminal (a broker process).

    /// From now on views are run by this process outside the broker: for
    /// a broker process, before any view is started. Never together with
    /// `add_view`: a reply for a requester whose address is a member of
    /// the broker goes to the member.
    pub fn run_views_outside(&mut self) {
        if self.views.is_none() {
            self.views = Some(Views::default());
            // No terminal of this process's own: each one attaches.
            self.terminals.clear();
        }
    }

    /// Starts `app`'s view for the terminal `seat` (again: a new
    /// instance in place of the one that ran). What the app's plugin
    /// tells its views is also the terminal's to hear ([`Driver::heard`]).
    pub fn open_view(
        &mut self,
        seat: SeatId,
        app: &str,
        module: Box<dyn psibase_broker::ModuleIo>,
    ) {
        if !psibase_broker::valid_app(app) {
            return crate::dev_log(&format!(
                "{app:?} is not an account's name: no view is started under it"
            ));
        }
        match self.views.as_mut() {
            Some(views) => {
                crate::dev_log(&format!("{app}: its view for terminal {seat} is run by the broker process, outside the broker"));
                views.start(seat, app, module, &self.user, &self.chain)
            }
            None => {
                self.broker.add_view(app, module);
            }
        }
        if self.listened.insert(app.to_string()) {
            self.broker.listen(app);
        }
    }

    /// A VIEW'S ONE TIMER (`term::screen::Api::wake`): `app`'s view on
    /// the terminal `seat` is told `tick` once, `ms` from now. (`app`
    /// empty: the terminal's own home screen, which is told nothing: the
    /// driver's step ends then, and the terminal looks at its clock.)
    ///
    /// NO VIEW CAN SPIN THE TERMINAL WITH IT. A view has one pending wake
    /// and one timer: asking again replaces both, and 0 takes them back.
    /// It is never sooner than `WAKE_SOONEST_MS` (a view that asks again
    /// at every tick is told at most twenty times a second) nor later
    /// than `WAKE_LATEST_MS`. A key to the view takes its wake back
    /// ([`Driver::tell_view`]), so no tick follows a key it was set before.
    /// A tick is only ever the answer to a wake: nothing repeats by itself.
    pub fn wake(&mut self, seat: SeatId, app: &str, ms: u32) {
        let tx = self.tx.clone();
        let Some(terminal) = self.terminals.get_mut(&seat) else {
            return;
        };
        if let Some((_, timer)) = terminal.wakes.remove(app) {
            timer.abort();
        }
        if ms == 0 {
            return;
        }
        terminal.wake_turn += 1;
        let turn = terminal.wake_turn;
        let ms = ms.clamp(term::WAKE_SOONEST_MS, term::WAKE_LATEST_MS);
        let woken = app.to_string();
        let timer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(ms as u64)).await;
            let _ = tx.send(Msg::Wake {
                seat,
                app: woken,
                turn,
            });
        });
        terminal
            .wakes
            .insert(app.to_string(), (turn, timer.abort_handle()));
    }

    /// Which wake `app`'s view (or one of the terminal's own screens) has
    /// pending on the terminal `seat`; none: it has none.
    pub fn wake_pending(&self, seat: SeatId, app: &str) -> Option<u64> {
        let terminal = self.terminals.get(&seat)?;
        terminal.wakes.get(app).map(|(turn, _)| *turn)
    }

    /// WHERE THE LISTENER OF `seat`'S SIGN-IN SCREEN HANDS WHAT THE BROWSER
    /// DELIVERED ([`crate::signin::Hand`]): into this driver's own channel.
    /// The loop waits on that channel, so the delivery itself wakes it; no
    /// screen looks for one from time to time.
    pub fn hand_over(&self, seat: SeatId) -> crate::signin::Hand {
        let tx = self.tx.clone();
        std::sync::Arc::new(move |handoff, delivery| {
            let handed = Msg::HandedOver {
                seat,
                handoff,
                delivery,
            };
            tx.send(handed).is_ok()
        })
    }

    /// What was handed over for `seat`'s sign-in screen since it last
    /// asked: its to take, or to drop (the tab of a delivery that is
    /// dropped is told that nobody was signed in).
    pub fn handed_over(&mut self, seat: SeatId) -> Vec<(u64, crate::handoff::Delivery)> {
        match self.terminals.get_mut(&seat) {
            Some(terminal) => std::mem::take(&mut terminal.handed),
            None => Vec::new(),
        }
    }

    /// A message to `app`'s view on the terminal `seat`, from the host
    /// itself: a key, a press, its size, what to present.
    pub fn tell_view(&mut self, seat: SeatId, app: &str, method: &str, body: Vec<u8>) {
        // A key takes the view's pending wake back: what it waited for was typed.
        if method == "key" {
            self.wake(seat, app, 0);
        }
        // A key, or the pointer (EVERY `mouse` message a terminal passes
        // on: a press, its release, each notch of the wheel), that the
        // person at this terminal gave the app's view: a moment of that
        // app's, taken BEFORE the view hears of it, so that what the key
        // causes is asked for too ([`Driver::moment`]).
        if (method == "key" || method == "mouse") && self.view_at(seat, app) {
            self.moment(app);
        }
        match self.views.as_mut() {
            Some(views) => views.notify(seat, app, method, body),
            None => self.broker.notify(
                &psibase_client_plugin::envelope::view_address(app),
                method,
                body,
            ),
        }
    }

    /// What `seat` is to read of the plugins' events since it last
    /// asked: of each app its last `notice` (a terminal shows a notice of
    /// an app that is not in front), the newest last
    /// ([`Terminal::hear`]); every terminal is kept the same. (With the
    /// views the broker's own members, a psicl of its own: what came out
    /// of the broker for somebody outside it, as it came.)
    pub fn heard(&mut self, seat: SeatId) -> Vec<psibase_broker::Outside> {
        match self.views {
            Some(_) => self
                .terminals
                .get_mut(&seat)
                .map(|terminal| std::mem::take(&mut terminal.heard))
                .unwrap_or_default(),
            None => self.broker.take_outside(),
        }
    }

    /// Answers a request about the screen that a view run outside the
    /// broker made earlier ([`crate::across`]).
    pub(crate) fn answer_view(
        &mut self,
        seat: SeatId,
        app: &str,
        local: u64,
        result: std::result::Result<Vec<u8>, String>,
    ) {
        if let Some(views) = self.views.as_mut() {
            views.answer(seat, app, local, result);
        }
    }

    /// Carries between the broker and the views this process runs outside
    /// it: replies and events out of the broker to the views, the views'
    /// requests into the broker, their calls about the screen answered
    /// here. Whether anything moved.
    fn carry_views(&mut self) -> bool {
        let Some(mut views) = self.views.take() else {
            return false;
        };
        let (rest, delivered) = views.take(self.broker.take_outside());
        // (Nobody's replies are dropped; of the events each terminal is
        // kept what its notice line reads: [`Terminal::hear`].)
        for event in rest
            .into_iter()
            .filter(|message| message.in_reply_to.is_none())
        {
            for terminal in self.terminals.values_mut() {
                terminal.hear(&event);
            }
        }
        let (calls, routed) = views.route(&mut self.broker);
        let mut carries = Vec::new();
        for (call, local) in calls {
            if call.method == "carry" && local != 0 {
                // (Answered later: `views` is put back first.)
                carries.push((call, local));
                continue;
            }
            // The screen of the terminal that view is on, and no other.
            let from = psibase_client_plugin::envelope::view_address(&call.app);
            let result = self.screen(call.seat, &call.app, &from, &call.method, &call.body);
            if local != 0 {
                views.answer(call.seat, &call.app, local, result);
            }
        }
        for line in std::mem::take(&mut views.log) {
            crate::dev_log(&line);
        }
        self.views = Some(views);
        for (call, local) in carries {
            let reply = crate::across::Reply::Outside {
                seat: call.seat,
                app: call.app.clone(),
                local,
            };
            crate::across::asked(self, call.seat, &call.app, reply, &call.body);
        }
        delivered || routed
    }

    /// Whether `account` can sign in with the key `key` of the vault: the
    /// node is asked for a token for a sign-in that key signs, as
    /// `psicl login` does, and the token is thrown away. The key must be
    /// unlocked. The failure is the node's word, put plainly: there is no
    /// such account, or the key is not that account's.
    pub async fn try_sign_in(&mut self, account: &str, key: &str) -> Result<()> {
        // An account's NAME, as at `psicl login`: never a number's text.
        let user = account
            .parse::<psibase::AccountName>()
            .map(|name| name.number())
            .map_err(|_| anyhow!("`{account}` is not an account name"))?;
        let node = self.node.as_nobody();
        // The signature is released by the broker of the user who signs in.
        let mut broker = Broker::new(account, &self.chain);
        let vault = &self.vault;
        let attempt = node
            .login(user, |transaction, sign_for, stored| {
                let signing = vault.prepare(key, transaction, sign_for, stored)?;
                let call = broker
                    .sign_in(signing.signed_hash.to_vec())
                    .map_err(|why| anyhow!("{why}"))?;
                Ok(VaultClient::assemble(
                    signing.packed,
                    vault.sign_digest(key, &call.digest)?,
                ))
            })
            .await;
        attempt
            .map(|_| ())
            .map_err(|error| crate::signin::plainly(account, &format!("{error:#}")))
    }

    /// Asks the node, once, whether it still takes this client's key for
    /// the signed-in account: a whole sign-in (the same trial the sign-in
    /// screen makes). So that a session whose key was replaced says so
    /// when it OPENS, not at the user's first transaction. Only where the
    /// key is unlocked already: nobody is asked a passphrase for a check.
    /// The answer comes as a message. THE TOKEN THE NODE GIVES IS KEPT: it
    /// is the session's from then on ([`renewal::Trial`]), so a session
    /// that opens with a token whose time is over signs in once, here, and
    /// not once more at its first read.
    ///
    /// NOT FOR A SESSION THAT IS OVER. The home's session is looked at
    /// first, as before a transaction reaches the key
    /// ([`Driver::look_at_session`]): where another process ended this
    /// session, the node is asked nothing, nothing is signed and nothing
    /// is kept. No message comes then, and none is waited for; the
    /// terminals are told what the home says now, at their next turn.
    ///
    /// NOT WHERE THE NODE ANSWERED IT WHILE THIS OPEN'S LIST WAS MADE
    /// (`list`: [`renewal::KeyTrial`]): that sign-in was the trial, and
    /// the open signs once. THE LOOK AT THE HOME'S SESSION IS MADE ALL THE
    /// SAME: only the sign-in is left out.
    ///
    /// The trial's thread, where a trial is made: nothing waits for it
    /// but a test.
    pub fn check_key(&mut self, list: renewal::KeyTrial) -> Option<std::thread::JoinHandle<()>> {
        let (Some(key), false) = (self.key.clone(), self.user.is_empty()) else {
            return None;
        };
        if !self.vault.is_unlocked(&key) {
            return None;
        }
        let Ok(user) = AccountNumber::from_exact(&self.user) else {
            return None;
        };
        let trial = self.trial()?;
        if list == renewal::KeyTrial::Answered {
            return None;
        }
        let (node, vault, tx, account, chain) = (
            self.node.as_nobody(),
            self.vault.clone(),
            self.tx.clone(),
            self.user.clone(),
            self.chain.clone(),
        );
        // (On a thread of its own: a broker is not sent between threads.)
        Some(std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            let mut broker = Broker::new(&account, &chain);
            let attempt = runtime.block_on(node.login(user, |transaction, sign_for, stored| {
                let signing = vault.prepare(&key, transaction, sign_for, stored)?;
                let call = broker
                    .sign_in(signing.signed_hash.to_vec())
                    .map_err(|why| anyhow!("{why}"))?;
                Ok(VaultClient::assemble(
                    signing.packed,
                    vault.sign_digest(&key, &call.digest)?,
                ))
            }));
            if let Ok(token) = &attempt {
                trial.keep(token);
            }
            // Only a refusal of the sign-in itself says the key is not the
            // account's; a node that cannot be reached says nothing.
            let refused = attempt.as_ref().err().map_or(false, |error| {
                format!("{error:#}").contains(crate::node::KEY_REFUSED)
            });
            let _ = tx.send(Msg::KeyChecked(!refused));
        }))
    }

    /// The vault, for the client's own sign-in screen.
    pub fn vault(&self) -> &VaultClient {
        &self.vault
    }

    /// The network's root with its port, for a link a browser opens.
    pub fn root_authority(&self) -> String {
        self.node.root_authority()
    }

    /// The accounts this client could sign in as: the keys of the vault
    /// (a key is named for its account).
    pub fn accounts(&self) -> Vec<String> {
        self.vault.names().unwrap_or_default()
    }

    // -----------------------------------------------------------------
    // The loop

    /// Carries messages until every module waits, serving the host calls
    /// that come up: AT MOST A BURST OF TURNS, and it says whether work is
    /// left.
    ///
    /// A turn is one pass of the broker, the host calls that pass put
    /// out, and what goes between the broker and the views this process
    /// runs outside it. Modules can keep each other going through the
    /// host, so that no turn is the last: a view that reads at each event
    /// of its plugin's, whose plugin says an event at each read; a plugin
    /// whose call to the host is answered at once and made again. The
    /// broker's most of a pass counts none of that (what the host hands a
    /// module between two passes is in neither of its counts). So the
    /// turns are counted here, by the broker's own figure
    /// ([`psibase_broker::broker::MAX_IN_A_PASS`]): after that many the
    /// burst is over.
    ///
    /// `true`: the burst ended with its last turn still moving. NOTHING
    /// IS REFUSED, ENDED OR TOLD THEN. What is left is where it was, in
    /// the broker's queue and the views', and the next call goes on from
    /// there: a chain longer than a burst arrives whole and in order.
    /// Whoever steps the driver comes round again at once: a step whose
    /// first burst left work carries no other ([`Driver::step`]), so
    /// after such a burst the process's own loop does what it does after
    /// a step.
    pub fn settle(&mut self) -> bool {
        self.burst().left
    }

    /// One burst ([`Driver::settle`]), and the two things it says of
    /// itself: whether it CARRIED ANYTHING, and whether WORK IS LEFT
    /// after it.
    ///
    /// THE BROKER IS ASKED WHETHER IT HAS SOMETHING TO CARRY, before the
    /// first pass, because a turn can bring something and move nothing
    /// here: a pass that carries a plugin's answer or its event to
    /// whoever waits outside the modules hands the host no call. What
    /// such a turn brought lies where only the one who stepped looks
    /// ([`Driver::step`]).
    pub(crate) fn burst(&mut self) -> Burst {
        let mut carried = self.broker.something_to_carry();
        let mut left = false;
        for _ in 0..psibase_broker::broker::MAX_IN_A_PASS {
            self.broker.set_now(self.now());
            let calls = self.broker.pump();
            let mut moved = !calls.is_empty();
            for call in calls {
                self.host_call(call);
            }
            moved |= self.carry_views();
            moved |= self.background_over();
            carried |= moved;
            left = moved;
            if !moved {
                break;
            }
        }
        for line in std::mem::take(&mut self.broker.log) {
            crate::dev_log(&line);
        }
        Burst { carried, left }
    }

    /// Waits for the next thing from outside (the network, the socket, a
    /// timeout), at most `limit`, and handles it. `false`: the time
    /// passed, and no work is left.
    ///
    /// WHERE ITS FIRST BURST CARRIED ANYTHING ([`Driver::burst`]) IT
    /// WAITS FOR NOTHING AND CARRIES NO SECOND ONE: ONE BURST A STEP. It
    /// takes what the channel holds now, tells the broker the time, and
    /// is over. It is `true` then: whoever steps looks at what the burst
    /// brought before anything is waited for, and comes round again at
    /// once. A step's own first burst carries what was left before it (a
    /// command's own burst that ended at its most, a terminal's turn,
    /// something handed to a module with no burst after it). Where it
    /// carries that to its end, nothing comes that says so: a wait there
    /// leaves what the burst brought (a command's answer, a frame to
    /// paint) unlooked at for as long as it lasts.
    ///
    /// WHERE THAT BURST ALSO LEFT WORK ([`Driver::settle`]) the step
    /// first gives the thread to the runtime once, so that what else
    /// runs there has its turn (a terminal's record is read, its frame
    /// is written, a timer comes due) and the loop that called this step
    /// looks at what it waits for beside the step. The next step's first
    /// burst goes on from where this one stopped. No clock is in it and
    /// no message to itself, and nothing is kept that says work is left
    /// or that something was carried: each burst says both anew.
    ///
    /// WHERE ITS FIRST BURST CARRIED NOTHING it waits as long as its
    /// caller said, and nothing wakes it; what it then handled is
    /// carried in the same step, by its one other burst.
    pub async fn step(&mut self, limit: Duration) -> bool {
        let Burst { carried, left } = self.burst();
        // From time to time: is each running module still what its app
        // has? Asked on a thread of its own; the answer comes as a message.
        if !self.checking_modules && self.last_module_check.elapsed() >= self.module_check {
            self.checking_modules = true;
            let (apps, tx) = (self.apps.clone(), self.tx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Modules(apps.changed()));
            });
        }
        let limit = match self.checking_modules {
            true => limit,
            false => limit.min(
                self.module_check
                    .saturating_sub(self.last_module_check.elapsed())
                    + Duration::from_millis(1),
            ),
        };
        let now = self.now();
        // THE NEXT DEADLINE IS WAITED FOR, whatever limit the caller gave,
        // and also while a question is open. A wait has no end then: it
        // moves with the question (`tick`), so only what is HELD counts,
        // which ends on real time. (When the question is answered the
        // loop turns for that answer, and the next step counts the waits
        // again.)
        let next = match self.questions_open() {
            true => self.broker.next_held_deadline(),
            false => self.broker.next_deadline(),
        };
        let until_deadline =
            next.map(|deadline| Duration::from_millis(deadline.saturating_sub(now) + 1));
        let wait = until_deadline.map_or(limit, |d| d.min(limit));
        let got = match (carried, left) {
            // (Not a wait of no time on the channel: whether that gives
            // the thread up, and for how long, is the timers' to say.
            // Here it is given up once and taken again at once.)
            (_, true) => {
                tokio::task::yield_now().await;
                self.rx.try_recv().ok()
            }
            // (The thread is not given up: whoever steps looks first at
            // what the burst brought.)
            (true, false) => self.rx.try_recv().ok(),
            (false, false) => tokio::time::timeout(wait, self.rx.recv())
                .await
                .ok()
                .flatten(),
        };
        let handled = match got {
            Some(msg) => {
                self.handle(msg);
                // Whatever else is already there.
                while let Ok(msg) = self.rx.try_recv() {
                    self.handle(msg);
                }
                true
            }
            None => false,
        };
        self.tick();
        // ONE BURST A STEP WHERE IT CARRIED ANYTHING: whoever steps has
        // come round before the next step's first burst.
        if carried {
            return true;
        }
        let left = self.settle();
        handled || left
    }

    /// This driver's clock, in milliseconds: the system's.
    fn now(&self) -> u64 {
        now_ms() + self.ahead_ms
    }

    /// Tells the broker the time, and fails what is late. Time a person
    /// spends on a question is not a module's: the broker is told how
    /// long a question was open since it was last told (also while the
    /// question is still open), and moves every WAIT by it. It moves no
    /// EXPIRY: the time is told whether or not a question is open, so a
    /// lifetime ends on real time while any terminal sits at a question.
    fn tick(&mut self) {
        let now = self.now();
        if let Some(since) = self.question_since.as_mut() {
            self.paused_ms += now.saturating_sub(*since);
            *since = now;
        }
        let paused = std::mem::take(&mut self.paused_ms);
        self.broker.expire(now, paused);
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            // A view's wake is due, if it is still the one it waits for.
            Msg::Wake { seat, app, turn } => {
                let due = self.terminals.get_mut(&seat).is_some_and(|terminal| {
                    let due = terminal.wakes.get(&app).is_some_and(|(t, _)| *t == turn);
                    if due {
                        terminal.wakes.remove(&app);
                    }
                    due
                });
                // (The terminal's own screens are told nothing: its step ends, and it looks.)
                if due && !app.is_empty() && app != SIGN_IN_WAKE {
                    self.tell_view(seat, &app, term::TICK, psio::to_pssz(&()));
                }
            }
            // For a terminal's sign-in screen: the terminal takes it when it acts, after this step.
            // (A terminal that is gone: dropped, and the tab is told that nobody was signed in.)
            Msg::HandedOver {
                seat,
                handoff,
                delivery,
            } => {
                if let Some(terminal) = self.terminals.get_mut(&seat) {
                    terminal.handed.push((handoff, delivery));
                }
            }
            Msg::PluginWake { app, turn } => self.wake_due(&app, turn),
            Msg::Done { id, result } => self.done(id, result),
            // The node's answer to a plugin's `account_names` or
            // `account_of`. (None waits: the answer of a lookup that is
            // over, which nobody is told.) IT IS A READ'S ANSWER: what
            // becomes of one that says the sign-in is not taken, and how
            // any other failure is told the plugin, is as for a plugin's
            // read of its own service ([`Driver::read_answered`]).
            Msg::Names { id, said } => {
                if let Some(naming) = self.naming.remove(&id) {
                    let (call, carried) = (naming.call.clone(), naming.carried.clone());
                    let result = said.and_then(|said| self.named(naming, &said));
                    self.read_answered(call, carried, result)
                }
            }
            Msg::Pushed {
                signed,
                carried,
                answer,
            } => self.push_answered(signed, carried, answer),
            Msg::Across(event) => crate::across::event(self, event),
            Msg::KeyChecked(still_this_accounts) => {
                if !still_this_accounts {
                    self.key_replaced();
                }
            }
            Msg::Read {
                call,
                carried,
                result,
            } => self.read_answered(call, carried, result),
            Msg::Renewed(number, outcome) => self.renewed(number, outcome),
            Msg::Verifiers { app, list } => match list {
                Ok(list) => {
                    crate::dev_log(&format!(
                        "{app}: evidence may name the verify services {}",
                        if list.is_empty() {
                            "(none)".to_string()
                        } else {
                            list.iter()
                                .map(|account| account.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        }
                    ));
                    // (The numbers as they are: the broker's type for an account is this one.)
                    self.broker.set_allowed_verifiers(&app, list);
                }
                Err(error) => {
                    // Not known: what waited is refused (an empty list),
                    // and the chain is asked again the next time.
                    let said = format!("{app}: which verify services are its own could not be read ({error:#}): evidence is refused");
                    crate::dev_log(&said);
                    // (Said where a person sees it: the plugin is told only that the verify service is not the app's.)
                    eprintln!("psicl: {said}");
                    self.broker.set_allowed_verifiers(&app, Vec::new());
                    self.broker.forget_allowed_verifiers(&app);
                }
            },
            // The chain's word on who bills goes to the broker as it is.
            // An account, or nobody: the broker keeps that for its life
            // and does not ask again. NOT READ IS NOT "NOBODY": the
            // broker is told that it was not said, so that what waited
            // goes on with nobody asked for fuel and the next transaction
            // asks the chain again. NOTHING IS SAID TO THE PERSON on any of
            // the three, and this host logs nothing of its own: where it
            // was not read, the broker's log has its one line, once.
            Msg::WhoBills(said) => match said {
                Ok(Some(account)) => self.broker.who_bills_said(&account.to_string()),
                Ok(None) => self.broker.who_bills_said(""),
                Err(_) => self.broker.who_bills_not_said(),
            },
            Msg::SigningHead { id, result } => match result {
                Ok((head, read, codes)) => self.push(id, head, read, codes),
                Err(error) => {
                    self.waiting.remove(&id);
                    self.broker.host_fail(id, &format!("{error:#}"));
                }
            },
            Msg::Described { id, app, lines } => {
                if let Some(seat) = self.waiting.get(&id).map(|waiting| waiting.0) {
                    // (Its terminal left meanwhile: declined, in `ask`.)
                    self.ask(
                        seat,
                        Question {
                            app,
                            title: "Sign this transaction?".to_string(),
                            lines,
                            kind: QuestionKind::Sign { call: id },
                        },
                    );
                }
            }
            Msg::Socket(event) => self.socket_event(event),
            Msg::Modules(changed) => {
                self.checking_modules = false;
                self.last_module_check = Instant::now();
                for (app, file) in changed {
                    self.module_changed(&app, &file);
                }
            }
            Msg::Door {
                call,
                carried,
                result,
            } => self.door_answered(call, carried, result),
            Msg::Subscribe(command) => {
                // Still wanted (its asker may have ended meanwhile)?
                let wanted = match &command {
                    events::Command::Subscribe { sub, .. } => self
                        .subs
                        .get(sub)
                        .map_or(false, |s| self.broker.is_open(s.call)),
                    _ => true,
                };
                if wanted {
                    let _ = self.asks_the_socket(command);
                } else if let events::Command::Subscribe { sub, .. } = &command {
                    self.subs.remove(sub);
                }
            }
        }
    }

    fn socket_event(&mut self, event: events::Event) {
        match event {
            events::Event::State(state) => {
                if let Connection::Reconnecting(why) | Connection::NotLive(why) = &state {
                    crate::dev_log(&format!("the event socket: {why}"));
                }
                if state != Connection::Live {
                    self.head = None;
                    // What the node said on a socket that is gone is not
                    // what it will say on the next (a reset: another
                    // branch): the next answers say where it is.
                    self.told_of = 0;
                    // And an account's row may not be there on another
                    // branch: the spellings are read again, for every app.
                    self.names.forget();
                }
                self.connection = state;
                // (A state is the socket's last word: where a connection
                // lives it says so, and where one ended its pause begins.)
                self.connects = false;
            }
            // The socket's pause is over: its next connection is being
            // made. What a person is told stays the last state's word.
            events::Event::Connects => self.connects = true,
            // The node's word on a connection's token: the sign-in's
            // matter ([`renewal`]).
            events::Event::NotTaken { carried } => self.hello_not_taken(carried),
            events::Event::Taken { carried } => self.hello_taken(&carried),
            events::Event::Head(head) => {
                self.told_of = self.told_of.max(head.block);
                self.head = Some(head);
                // A subscription that was answered AFTER its app's last
                // failure and kept since is a good one: the end of that
                // app's row and count ([`Driver::ends_the_record`]). One
                // that stood before the failure ends nothing, and neither
                // does any while a call of the app's is held: THE WAIT IS A
                // FLOOR, and a head does not take it away.
                let ended: Vec<String> = self
                    .subs
                    .values()
                    .filter(|sub| self.ends_the_record(sub))
                    .map(|sub| sub.app.clone())
                    .collect();
                for app in ended {
                    self.failed_subs.remove(&app);
                }
                // The block moved on for everybody, also for those it held
                // nothing for.
                let calls: Vec<u64> = self
                    .subs
                    .values_mut()
                    .filter(|sub| sub.answered.map_or(false, |at| head.block > at))
                    .filter_map(|sub| sub.tells_of(head.block, 0).then_some(sub.call))
                    .collect();
                let update = psio::to_pssz(&host::Update {
                    block: head.block,
                    answer: None,
                    events: vec![],
                    // Of the block's own event, which this is.
                    time: block_seconds(&head),
                });
                for call in calls {
                    self.broker.host_reply(call, NEXT, update.clone());
                }
            }
            events::Event::Answer {
                sub,
                block,
                status,
                body,
                carried,
            } => {
                if status == 200 {
                    self.told_of = self.told_of.max(block);
                }
                let applied = self.floor(None);
                let now = self.now();
                let Some(entry) = self.subs.get(&sub) else {
                    return;
                };
                let (call, command) = (entry.call, entry.command.clone());
                // 401, BY THE STATUS ALONE: the node does not take the token
                // the query's message named. That is the sign-in's matter
                // and no refusal of the service's: the subscription stays,
                // its plugin is told nothing, and the query goes the road
                // of a refused read ([`Driver::query_not_taken`]).
                if let (401, Some(command)) = (status, command) {
                    return self.query_not_taken(sub, call, command, carried);
                }
                // (Any other answer to a query that was asked again for the
                // sign-in: answered, the node's word on the token that ask
                // carried.)
                self.query_answered(call, status == 200, &carried);
                let Some(entry) = self.subs.get_mut(&sub) else {
                    return;
                };
                let floor = applied.max(entry.at_least);
                if status != 200 {
                    let app = entry.app.clone();
                    self.subs.remove(&sub);
                    if let Some(socket) = &self.socket {
                        let _ = socket.send(events::Command::Unsubscribe { sub });
                    }
                    let text = crate::node::query_refused_words(status, &body);
                    self.sub_failed(&app);
                    self.broker
                        .host_fail(call, &crate::node::refused_query(status, &text));
                    return;
                }
                // Of too early a block (below the session's own last
                // applied transaction, or `--at-least-block`): asked
                // again, 300 ms from now ([`ASK_AGAIN`]). A CLOCK ASKS
                // HERE, and a hold of the app's next ones does not stop it.
                if block < floor && entry.asked_again < ASK_AGAIN.0 {
                    if let Some(command) = entry.command.clone() {
                        entry.asked_again += 1;
                        if let Some(socket) = &self.socket {
                            let _ = socket.send(events::Command::Unsubscribe { sub });
                        }
                        let tx = self.tx.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(ASK_AGAIN.1).await;
                            let _ = tx.send(Msg::Subscribe(command));
                        });
                        return;
                    }
                }
                // The answer to a query this host compiled, as the GraphQL
                // answer the plugin asked for.
                let body = match entry
                    .compiled
                    .as_ref()
                    .map(|compiled| compiled.answer(&body))
                {
                    None => body,
                    Some(Ok(crate::pql::Answer::Json(json))) => json,
                    Some(unread) => {
                        // The service has other field definitions than the
                        // schema held (it was upgraded), or answered what
                        // cannot be read with it: the schema is forgotten,
                        // and the plugin's next subscription fetches it.
                        let app = entry.app.clone();
                        self.subs.remove(&sub);
                        self.node.doors.forget(&app);
                        // IT CAME TO NOTHING, as a refusal does: the app's
                        // next subscriptions are held ([`Driver::held_now`]),
                        // so a service that goes on answering what cannot
                        // be read is not asked as fast as its plugin asks
                        // again.
                        self.sub_failed(&app);
                        if let Some(socket) = &self.socket {
                            let _ = socket.send(events::Command::Unsubscribe { sub });
                        }
                        let why = match unread {
                            Err(why) => why,
                            _ => "the service has other field definitions than the query was compiled for: subscribe again".to_string(),
                        };
                        self.broker.host_fail(call, &failure(kind::REFUSED, why));
                        return;
                    }
                };
                entry.answered = Some(block);
                // (That it was answered does not yet say it was of use to
                // the plugin: `let_go`. THE FIRST ANSWER'S TIME STAYS: an
                // answer that comes again is no new subscription.)
                entry.at.get_or_insert(now);
                entry.told = block;
                // (One that was held and passed on is answered now: what
                // its app shows is followed again, [`Driver::said_to`].)
                self.passed_on.remove(&call);
                let time = time_if_head(&self.head, block);
                let update = host::Update {
                    block,
                    // As the service gave it, or as it was read above.
                    answer: Some(body),
                    events: vec![],
                    // An answer says its block and not when that was: the
                    // time is known only if it is the head's block.
                    time,
                };
                self.broker.host_reply(call, NEXT, psio::to_pssz(&update));
            }
            events::Event::Events {
                sub,
                block,
                time,
                bodies,
            } => {
                self.told_of = self.told_of.max(block);
                if let Some(entry) = self.subs.get_mut(&sub).filter(|s| s.answered.is_some()) {
                    // (A notice with nothing in it, of a block already told of, is not said again.)
                    if !entry.tells_of(block, bodies.len()) {
                        return;
                    }
                    let update = host::Update {
                        block,
                        answer: None,
                        events: bodies,
                        // As the node said it with the events.
                        time: Some(time),
                    };
                    self.broker
                        .host_reply(entry.call, NEXT, psio::to_pssz(&update));
                }
            }
            events::Event::Ended { sub, reason } => {
                // The chain switched forks (or the node cannot say what
                // happened since): the spellings read are another chain's.
                if psibase_client_plugin::failure_parts(&reason).0 == kind::RESET {
                    self.names.forget();
                }
                // A SUBSCRIPTION ENDS AT THE SOCKET, whatever ended it there
                // (`events`: a newer one of its service took its place; the
                // node no longer keeps the blocks since its answer; the
                // chain switched forks; the connection is gone). IT IS
                // ASKED WHAT ONE LET GO OF IS ASKED
                // ([`Driver::ends_the_record`]): one that was answered
                // after its app's record and kept says the record is over
                // when it stops being followed, as it would have said at
                // the next head. Asked FIRST, while it is on the list; then
                // it leaves, and its call is failed. NOTHING MORE OF A
                // LET-GO IS ASKED: one that ends here is not counted as
                // short-lived, however soon after its answer, and no
                // record is made of it.
                // (So a held call that a moment passed on, and that takes
                // the place of such a one, ends the record: the person
                // asked for it. Whatever that moment passed on is no
                // longer held when this is heard, also where it passed on
                // more than one: the socket's words come with a later step
                // of the driver, [`Driver::pass_on`].)
                let ends = self
                    .subs
                    .get(&sub)
                    .filter(|entry| self.ends_the_record(entry))
                    .map(|entry| entry.app.clone());
                if let Some(app) = ends {
                    self.failed_subs.remove(&app);
                }
                if let Some(entry) = self.subs.remove(&sub) {
                    self.broker.host_fail(entry.call, &reason);
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // The host's services

    fn host_call(&mut self, call: HostCall) {
        if call.kind == Kind::View {
            return self.screen_call(call);
        }
        self.plugin_asks(call, None)
    }

    /// A plugin's call is made, and where it cannot be the plugin is told
    /// why. `door`: how the call's service takes a query, where the host
    /// asked the service that for this call ([`Msg::Door`]).
    fn plugin_asks(&mut self, call: HostCall, door: Option<crate::pql::Door>) {
        let id = call.id;
        if let Err(error) = self.plugin_call(call, door) {
            self.broker.host_fail(id, &format!("{error:#}"));
        }
    }

    /// A view's only calls to the host: what it shows. (A view that is a
    /// member of the broker; one run outside it never asks the broker.)
    fn screen_call(&mut self, call: HostCall) {
        if call.method == "carry" && !call.notification {
            return crate::across::asked(
                self,
                0,
                &call.app,
                crate::across::Reply::Member(call.id),
                &call.body,
            );
        }
        let result = self.screen(0, &call.app, &call.from, &call.method, &call.body);
        if !call.notification {
            match result {
                Ok(bytes) => self.broker.host_reply(call.id, OK, bytes),
                Err(why) => self.broker.host_fail(call.id, &why),
            }
        }
    }

    /// What `app`'s view (`from`) on the terminal `seat` says to its
    /// screen or asks about it: the answer, or the refusal in words.
    /// Wherever the view runs. It is THAT terminal's screen, list of apps
    /// and way out: no view draws on, opens an app on, or ends another
    /// terminal's session.
    fn screen(
        &mut self,
        seat: SeatId,
        app: &str,
        from: &str,
        method: &str,
        body: &[u8],
    ) -> std::result::Result<Vec<u8>, String> {
        use term::screen::api::args as screen;
        if !self.terminals.contains_key(&seat) {
            return Err("the terminal this view was on has gone".to_string());
        }
        let accounts = match method {
            "identity" | "switch_to" => self.accounts(),
            _ => Vec::new(),
        };
        let terminal = self.terminals.get_mut(&seat).unwrap();
        let result = match method {
            "frame" => psio::from_pssz::<screen::frame>(body).map(|a| {
                terminal.frames.insert(app.to_string(), a.frame);
            }),
            "hint" => psio::from_pssz::<screen::hint>(body).map(|a| {
                terminal.hints.insert(app.to_string(), a.text);
            }),
            "quit" => {
                terminal.view_done = Some(app.to_string());
                Ok(())
            }
            "wake" => {
                let ms = psio::from_pssz::<screen::wake>(body).map(|a| a.ms);
                if let Ok(ms) = ms {
                    self.wake(seat, app, ms);
                }
                return Ok(vec![]);
            }
            // The bytes of a file the user named, for a view (which has
            // no file system): a plain file of bounded size, nothing else.
            "file" => {
                let read = psio::from_pssz::<screen::file>(body)
                    .map_err(|e| anyhow!("{e}"))
                    .and_then(|a| read_user_file(&a.path));
                return read
                    .map(|bytes| psio::to_pssz(&bytes))
                    .map_err(|error| format!("{error:#}"));
            }
            "identity" => {
                let identity = term::Identity {
                    user: self.user.clone(),
                    network: self.node.root_host().to_string(),
                    accounts,
                };
                return Ok(psio::to_pssz(&identity));
            }
            "apps" => {
                let entries: Vec<term::AppEntry> = terminal
                    .listed
                    .iter()
                    .map(|name| term::AppEntry {
                        name: name.clone(),
                        open: terminal.open_apps.contains(name),
                    })
                    .collect();
                return Ok(psio::to_pssz(&entries));
            }
            "open" => {
                // (WHO asked is kept with it: the terminal hears one view.
                // The answer is the same whether it will be heard or not.)
                if let Ok(a) = psio::from_pssz::<screen::open>(body) {
                    asked_by(&mut terminal.open_asked, app, a.app);
                }
                return Ok(vec![]);
            }
            "sign_in" => {
                let then = psio::from_pssz::<screen::sign_in>(body)
                    .map(|a| a.then)
                    .unwrap_or_default();
                asked_by(&mut terminal.sign_in_asked, app, then);
                return Ok(vec![]);
            }
            "switch_to" | "sign_out" => {
                let to = match method {
                    "switch_to" => psio::from_pssz::<screen::switch_to>(body)
                        .ok()
                        .map(|a| a.account),
                    _ => None,
                };
                if method == "switch_to" && to.as_ref().map_or(true, |a| !accounts.contains(a)) {
                    return Err("the vault has no key for that account".to_string());
                }
                terminal.switch = Some(to);
                terminal.quit = true;
                return Ok(vec![]);
            }
            _ => return Err("a view asks the host for nothing but its screen".to_string()),
        };
        if let Err(error) = result {
            crate::dev_log(&format!("{from}: {method}: {error}"));
        }
        Ok(vec![])
    }

    /// THE CLIENT ONE READ OF A PLUGIN'S GOES WITH: the token as it is
    /// now, in a holder of its own ([`Node::fixed`]); and whether nobody
    /// is signed in ([`Node::asked_by_nobody`]): what the node answers as
    /// nobody's is a guest's answer, and no answer for a person.
    fn a_reads_client(&self) -> Node {
        self.node.fixed().asked_by_nobody(self.user.is_empty())
    }

    /// `door`: what a call that waited for its service's door was given
    /// ([`Msg::Door`]); used for that call, and kept nowhere.
    fn plugin_call(&mut self, call: HostCall, door: Option<crate::pql::Door>) -> Result<()> {
        let bad = |e: psio::pssz::PsszError| anyhow!("{}: bad arguments: {e}", call.method);
        let id = call.id;
        match call.method.as_str() {
            // A plugin's reads of its own service (`query`, `read`,
            // `read_at`). Their answer comes to the loop WITH THE CALL and
            // the token the request went with ([`Msg::Read`]): a read the
            // node refused because of the sign-in is made again after a
            // quiet renewal ([`Driver::read_answered`]). (Each read's
            // client holds the token as it is when the read is handed on,
            // alone: what the session comes to hold while the read is at
            // the node is not the token the node refused:
            // [`Driver::a_reads_client`].)
            "query" => {
                let a: args::query = psio::from_pssz(&call.body).map_err(bad)?;
                let (node, tx, service, at_least) = (
                    self.a_reads_client(),
                    self.tx.clone(),
                    call.app.clone(),
                    self.floor(self.whose(call.root)),
                );
                tokio::spawn(async move {
                    let result = read_at_least(
                        &node,
                        &service,
                        &a.request,
                        at_least,
                        "the session's own last transaction, or --at-least-block",
                    )
                    .await
                    .map(|answer| psio::to_pssz(&answer.body));
                    let _ = tx.send(Msg::Read {
                        call,
                        carried: node.token.get(),
                        result,
                    });
                });
            }
            // The same with the block the answer was read at.
            "read" => {
                let a: args::read = psio::from_pssz(&call.body).map_err(bad)?;
                let (node, tx, service, at_least) = (
                    self.a_reads_client(),
                    self.tx.clone(),
                    call.app.clone(),
                    self.floor(self.whose(call.root)),
                );
                tokio::spawn(async move {
                    let result = read_at_least(
                        &node,
                        &service,
                        &a.request,
                        at_least,
                        "the session's own last transaction, or --at-least-block",
                    )
                    .await
                    .map(|answer| psio::to_pssz(&answer));
                    let _ = tx.send(Msg::Read {
                        call,
                        carried: node.token.get(),
                        result,
                    });
                });
            }
            // A read of a block or later: asked again while the node's
            // answer is of an earlier one.
            "read_at" => {
                let a: args::read_at = psio::from_pssz(&call.body).map_err(bad)?;
                let floor = self.floor(self.whose(call.root));
                let (node, tx, service, at_least) = (
                    self.a_reads_client(),
                    self.tx.clone(),
                    call.app.clone(),
                    a.at_least.max(floor),
                );
                // Which asked for the block: the plugin (an event or a
                // write of that block), or this session's own floor.
                let why = if a.at_least >= floor {
                    "the plugin asked: an event or a write of that block"
                } else {
                    "the session's own last transaction"
                };
                tokio::spawn(async move {
                    let result = read_at_least(&node, &service, &a.request, at_least, why)
                        .await
                        .map(|answer| psio::to_pssz(&answer));
                    let _ = tx.send(Msg::Read {
                        call,
                        carried: node.token.get(),
                        result,
                    });
                });
            }
            "subscribe" => {
                let a: args::subscribe = psio::from_pssz(&call.body).map_err(bad)?;
                if a.request.content_type == host::HEAD {
                    // The chain's head, which is on the socket for
                    // everybody, a guest too: nothing is asked of the node
                    // for it, and IT IS NEVER HELD.
                    self.next_sub += 1;
                    let sub = self.next_sub;
                    self.events_socket();
                    let block = self.head.map_or(0, |head| head.block);
                    self.subs.insert(
                        sub,
                        Sub {
                            call: id,
                            app: call.app.clone(),
                            answered: Some(block),
                            at: None,
                            request: Asks::default(),
                            command: None,
                            asked_again: 0,
                            at_least: 0,
                            told: block,
                            compiled: None,
                        },
                    );
                    let update = host::Update {
                        block,
                        answer: Some(Vec::new()),
                        events: vec![],
                        time: self.head.as_ref().and_then(block_seconds),
                    };
                    self.broker.host_reply(id, NEXT, psio::to_pssz(&update));
                    self.asked_while_closed();
                    return Ok(());
                }
                // AFTER ONE OF THE APP'S CAME TO NOTHING IT IS HELD, before
                // anything is asked for it: its call stays open, nothing is
                // scheduled, and a moment of the person's in that app that
                // comes after the wait has it made again
                // ([`Driver::held_now`], [`Driver::pass_on`]). A call that
                // comes back with its door is asked this again, as the
                // browser host asks before a query is made ready and
                // before it is sent: one of the app's may have come to
                // nothing meanwhile.
                let asks: Asks = (a.request.content_type.clone(), a.request.body.clone());
                if self.passing != Some(id) && self.held_now(&call.app, &asks) {
                    // (As the bar says it, [`HELD_REASON`]: a moment inside
                    // the wait passes nothing on.)
                    crate::dev_log(&format!(
                        "{}: its subscription is held until a moment in it that comes after the wait",
                        call.app
                    ));
                    self.held.insert(id, (call.clone(), door));
                    // (Held, it is not sent: where the renewal of the
                    // sign-in made this call again, what it kept for that
                    // send leaves here.)
                    self.held_unsent(id);
                    return Ok(());
                }
                if self.a_guest() {
                    // Nobody is signed in and the node knows this client as
                    // a guest: such a node tells a guest of blocks and
                    // nothing more, and CLOSES the socket of one that asks
                    // a service's query (for every app on it). So the
                    // query is not sent: it is failed here, as not signed
                    // in, AT ONCE the first time, and that is a
                    // subscription that came to nothing. So the next one
                    // of a plugin that asks again at once is HELD like any
                    // other (it does not spin, and no timer is set for
                    // it), and failed in the same words when a moment
                    // passes it on.
                    // AND NOTHING IS ASKED OF THE NODE FOR IT FIRST: how the
                    // service takes a query (its door) changes nothing of
                    // what a guest is told, so the door is not asked.
                    self.sub_failed(&call.app);
                    return Err(anyhow!(
                        "{}",
                        failure(
                            kind::NOT_SIGNED_IN,
                            "sign in to follow this live: the network tells a guest of blocks only",
                        )
                    ));
                }
                // How the service takes a query: as this call was given it,
                // or as the session knows it.
                let door = door.or_else(|| self.node.doors.known(&call.app));
                if a.request.content_type == host::GRAPHQL && door.is_none() {
                    // How the service takes a query is not known yet: it
                    // is asked (once a session), and the call made then
                    // WITH WHAT THAT REQUEST CAME TO, whatever it is: the
                    // door is asked once for a call.
                    // THAT REQUEST IS THE HOST'S OWN, MADE AS A READ IS
                    // (with the read's client: the token it went with is
                    // known when its answer comes) AND ANSWERED BY A
                    // READ'S RULE ([`Driver::door_answered`]): where it
                    // fails as a request the plugin is told as a read's
                    // failed request is ([`told_the_plugin`]), and where
                    // the node refuses it with its sign the sign-in is
                    // renewed, once.
                    let (node, tx, call) = (self.a_reads_client(), self.tx.clone(), call.clone());
                    tokio::spawn(async move {
                        let result = node.door(&call.app).await.map(|(door, _)| door);
                        let _ = tx.send(Msg::Door {
                            call,
                            carried: node.token.get(),
                            result,
                        });
                    });
                    return Ok(());
                }
                self.next_sub += 1;
                let sub = self.next_sub;
                // GraphQL text for a service that takes pql is compiled
                // here, as for a read; the answer is read with it when it comes.
                let (request, compiled) = match door {
                    Some(crate::pql::Door::Pql(schema))
                        if a.request.content_type == host::GRAPHQL =>
                    {
                        let text = std::str::from_utf8(&a.request.body)
                            .map_err(|_| anyhow!("the query is not text"))?;
                        match crate::pql::compile(&schema, text) {
                            Ok(crate::pql::Text::Compiled(compiled)) => {
                                (host::Query::pql(compiled.body.clone()), Some(compiled))
                            }
                            Ok(crate::pql::Text::Answered(_)) => {
                                return Err(anyhow!(
                                    "a question about the schema is read, not subscribed to"
                                ))
                            }
                            Err(_) => {
                                // Not in the schema held: as text to
                                // `/graphql`, where the service's own door
                                // may have it and the node's otherwise says
                                // why not (node.rs: `text_door`). A schema
                                // seen fresh to lack some text stays; any
                                // other may be an old one and is asked for
                                // by the plugin's next read.
                                if !self.node.doors.lacks(&call.app, schema.hash) {
                                    self.node.doors.forget(&call.app);
                                }
                                (a.request, None)
                            }
                        }
                    }
                    _ => (a.request, None),
                };
                self.subs.insert(
                    sub,
                    Sub {
                        call: id,
                        app: call.app.clone(),
                        answered: None,
                        at: None,
                        request: asks,
                        command: None,
                        asked_again: 0,
                        at_least: self.at_least_of(self.whose(call.root)),
                        told: 0,
                        compiled,
                    },
                );
                // (For tests: a query swapped for one the service does not have goes as text, and its answer is the
                // service's own, read by the plugin, not by what the plugin's query was compiled with.)
                if !self.break_compiled
                    && self
                        .break_queries
                        .get(&call.app)
                        .map_or(false, |left| *left > 0)
                {
                    if let Some(entry) = self.subs.get_mut(&sub) {
                        entry.compiled = None;
                    }
                }
                let command = subscription(
                    sub,
                    &call.app,
                    request,
                    self.break_queries.get_mut(&call.app),
                )?;
                if let Some(entry) = self.subs.get_mut(&sub) {
                    entry.command = Some(command.clone());
                }
                // (It was not held, or a moment passed it on: asked for now.)
                self.asks_the_socket(command)?;
            }
            // From the broker: a subscription its plugin let go of.
            psibase_broker::broker::CANCELLED => {
                // (One that is HELD was not asked for, and now never is.)
                self.held.remove(&id);
                let found = self
                    .subs
                    .iter()
                    .find(|(_, s)| s.call == id)
                    .map(|(sub, _)| *sub);
                if let Some(sub) = found {
                    let entry = self.subs.remove(&sub).unwrap();
                    self.let_go(&entry);
                    if let Some(socket) = &self.socket {
                        let _ = socket.send(events::Command::Unsubscribe { sub });
                    }
                }
            }
            // From the broker: an app's own view to bring to the front,
            // for a decision that app explains. Whose view and on whose
            // account are the broker's word.
            PRESENT => {
                let presentation: Presentation = psio::from_pssz(&call.body).map_err(bad)?;
                // On the terminal whose view's request needs the decision,
                // and on no other: the person at another terminal did not
                // ask for anything. Nobody's (the plugin serves no request)
                // is brought to nobody's front, with a broker of its own
                // too: the request is on the plugin's record all the same.
                let seat = self.terminal_that_asked(call.root).filter(|seat| {
                    self.terminals
                        .get(seat)
                        .map_or(false, |terminal| terminal.can_present)
                });
                // WHAT THE APP HAS QUEUED THERE: whether this request is
                // among it, and how many there are.
                let (queued, own) = seat.map_or((false, 0), |seat| {
                    let own = self.term(seat).presentations.iter();
                    let own = own.filter(|queued| queued.app == presentation.app);
                    own.fold((false, 0), |(queued, own), other| {
                        (queued || other.request == presentation.request, own + 1)
                    })
                });
                let Some(seat) = seat.filter(|_| queued || own < MOST_QUEUED) else {
                    // Nobody is there to be shown it, OR THE APP HAS ITS
                    // MOST QUEUED THERE ([`MOST_QUEUED`]). The request is on
                    // the plugin's record; the user decides it in that app
                    // whenever they open it. (Never shown: a caller that
                    // was parked for it already is answered with the
                    // plugin's refusal as it was; nothing is delivered to
                    // the plugin a second time.) Ended for every terminal:
                    // another one that holds it queued, or shows a view
                    // for it, is not left with it.
                    self.presentation_undecided(&presentation.app, &presentation.request);
                    return Err(anyhow!(
                        "{}",
                        psibase_client_plugin::Error::needs_user(
                            &presentation.app,
                            &presentation.request,
                            "no view can be shown now"
                        )
                    ));
                };
                // A REQUEST THAT IS QUEUED THERE ALREADY IS QUEUED ONCE: the
                // broker has one record for it, however many askings wait
                // for it, and it is shown once. (So the app's most is not
                // asked of it: a refusal would end that record, and with
                // it the one that is queued.)
                // PRESENTED FOR THIS TERMINAL NOW, IT IS NO LONGER ONE THAT
                // ENDED THERE: what the terminal was told of an end of
                // this request, and has not read off its list yet, was
                // an end of the record before this one. (Kept, the
                // terminal's turn passes over the queued one where it
                // shows a view for the request already, and then leaves
                // that view: the asking waits for a view that is not
                // shown.) AND THE TERMINAL HOLDS THE REQUEST AGAIN: it
                // has not read that end, so it shows the view still, or
                // has the request before it in the turn that runs, or
                // gave the view up for that end a moment ago
                // (`tui::App::leave_presentation`), or held the request
                // queued and no more when that end came (it was held
                // again here before). In the last two it shows no view
                // for the request, and takes it, queued here, where a
                // turn of its next takes its queue. The next end of
                // the request is one it is told.
                let terminal = self.terminal(seat);
                if terminal.take_end(&presentation.app, &presentation.request) {
                    let pair = (presentation.app.clone(), presentation.request.clone());
                    terminal.taken.insert(pair);
                }
                if !queued {
                    terminal.presentations.push_back(presentation);
                }
                // The request of a view at the root of this waits for the
                // user now. The broker tells its members (`held`) and
                // nobody outside it: a view this process runs is told
                // here, so that its own clock for that request stops.
                if let Some(views) = self.views.as_mut() {
                    views.held(call.root);
                }
                self.broker.host_reply(id, OK, vec![]);
            }
            DISMISS => {
                let presentation: Presentation = psio::from_pssz(&call.body).map_err(bad)?;
                // The decision is made: the request is over for every
                // terminal, as one that ended with nothing decided is.
                self.presentation_over(&presentation.app, &presentation.request);
            }
            // From the broker: one transaction, its actions stamped with
            // the service of the plugin that added each. THE BODY IS THE
            // BROKER'S RECORD OF IT (a packed `SubmitCall`), read strictly
            // ([`submit_said`]): bytes that are not that record are no
            // transaction, and nothing is signed for them.
            psibase_broker::broker::SUBMIT => {
                let said = submit_said(&call.body)
                    .map_err(|why| anyhow!("{}: bad arguments: {why}", call.method))?;
                // (Asked for for the request of the command that runs,
                // or of the plugin's own accord: the command's run goes
                // by what becomes of it, [`Driver::known`].)
                if let Some(whose) = self.counts_for_the_command(&call) {
                    self.sent_meanwhile.asked(id, whose);
                }
                self.submit(call, said)?;
            }
            // From the broker: which verify services may this app's plugin
            // name in evidence? The chain says (see `verifiers_of`);
            // nothing of the answer comes from the plugin.
            psibase_broker::broker::VERIFIERS => {
                let (node, tx, app) = (self.node.clone(), self.tx.clone(), call.app.clone());
                tokio::spawn(async move {
                    let list = verifiers_of(&node, &app).await;
                    let _ = tx.send(Msg::Verifiers { app, list });
                });
            }
            // From the broker: who bills on this network? The chain says
            // (see `who_bills_of`); nothing of the answer comes from a
            // plugin. Asked ONLY HERE, when the broker asks: at the first
            // transaction that comes to the fuel step, and at each one
            // after it for as long as the chain has not said. No clock
            // asks, and a read that failed is not made again by itself.
            psibase_broker::broker::WHO_BILLS => {
                let (node, tx) = (self.node.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let _ = tx.send(Msg::WhoBills(who_bills_of(&node).await));
                });
            }
            // SENDING IN THE BACKGROUND ([`crate::background`]): the three
            // calls a plugin has. What is sent is judged in `submit`.
            //
            // Whether the person's switch is on for the asking plugin's own
            // app (the broker's stamp of it, and nothing in the arguments),
            // for who is signed in. Nobody is asked, nothing is written.
            "background" => {
                let on = !self.user.is_empty()
                    && crate::background::Switches::of(&self.home, &self.chain, &self.user)
                        .on(&call.app);
                self.broker.host_reply(id, OK, psio::to_pssz(&on));
            }
            // THE APP ASKS THE PERSON, ONCE. Taken only inside a request the
            // app's OWN view made that is still open; then, by the person's
            // row: on, true; off, false; NO QUESTION either way. Never
            // asked: psicl's own question at the terminal whose view asked
            // (`decide` keeps the answer). A run nobody sits at is not
            // asked, `--yes` or not: `--yes` answers a plugin's questions,
            // and this one is not the plugin's.
            "background_ask" => {
                use crate::background::{question_lines, words_fault, Switches, NAME, REASON_MAX};
                let app = call.app.clone();
                let refuse = |why: String| {
                    anyhow!("{}", failure(kind::HOST, format!("background_ask: {why}")))
                };
                let Some(seat) = self.own_view_asking(&call) else {
                    return Err(refuse(format!("{app} asks this from its own open view, inside a request that view made: nobody is asked otherwise")));
                };
                if self.user.is_empty() {
                    return Err(anyhow!("{}", failure(kind::NOT_SIGNED_IN, "sign in first")));
                }
                let a: args::background_ask = psio::from_pssz(&call.body).map_err(bad)?;
                if let Some(fault) = words_fault(&a.reason, REASON_MAX) {
                    return Err(refuse(format!("the reason: {fault}")));
                }
                // ASKED BEFORE: the answer that is kept.
                if let Some(row) = Switches::of(&self.home, &self.chain, &self.user).get(&app) {
                    self.broker.host_reply(id, OK, psio::to_pssz(&row.on));
                    return Ok(());
                }
                if self.unattended_of(Some(seat)).is_some() {
                    return Err(refuse(format!(
                        "nobody is here to be asked: open {app} at a terminal to be asked"
                    )));
                }
                // The question is up already: this call waits for the same
                // answer. ONE MORE THAN MAY WAIT FOR THIS TERMINAL'S VIEW
                // ([`MOST_JOINED`]) IS REFUSED, in the one sentence alone;
                // those that wait stay, and so does the question. (Every
                // call that comes here has a terminal: the one whose view
                // made the request it serves, attached and attended.)
                for question in self
                    .terminals
                    .values_mut()
                    .flat_map(|terminal| terminal.questions.iter_mut())
                {
                    if let QuestionKind::Background {
                        app: asked,
                        waiting,
                        ..
                    } = &mut question.kind
                    {
                        if *asked == app {
                            let here = waiting.iter().filter(|(_, _, at)| *at == seat);
                            if here.count() >= MOST_JOINED {
                                return Err(anyhow!(
                                    "{}",
                                    failure(kind::HOST, not_asked_words(&app))
                                ));
                            }
                            waiting.push((id, call.root, seat));
                            return Ok(());
                        }
                    }
                }
                self.ask(
                    Some(seat),
                    // THE QUESTION IS PSICL'S OWN: its fixed sentences, and
                    // the app's reason set apart as what the app says
                    // (`question_lines`). Nothing of the reason words what
                    // is approved: psicl cannot check it against what the
                    // plugin sends later.
                    Question {
                        app: app.clone(),
                        title: NAME.to_string(),
                        lines: question_lines(&app, &a.reason),
                        kind: QuestionKind::Background {
                            app,
                            reason: a.reason,
                            waiting: vec![(id, call.root, seat)],
                        },
                    },
                );
            }
            // ONE WAKE: answered AT the time by this driver's clock, never
            // before it; a time that has passed, at once. ONE IS PENDING
            // FOR AN APP: a later one replaces it, and the one replaced
            // ends with a failure that says so. It is kept WHILE A VIEW OF
            // THE APP IS OPEN (`background_over` ends it with the last).
            // Nothing repeats, and it is not tied to the switch: a wake is
            // only a clock.
            "wake_at" => {
                let refuse =
                    |why: String| anyhow!("{}", failure(kind::HOST, format!("wake_at: {why}")));
                let a: args::wake_at = psio::from_pssz(&call.body).map_err(bad)?;
                if a.unix_seconds > crate::background::WAKE_LATEST_S {
                    return Err(refuse("the time is whole seconds since 1970".to_string()));
                }
                if self.view_open(&call.app).is_none() {
                    return Err(refuse(format!(
                        "a wake is kept while a view of {} is open: none is",
                        call.app
                    )));
                }
                self.wake_over(&call.app, "replaced by a later wake");
                self.set_wake(&call.app, id, a.unix_seconds * 1000);
            }
            "ask" => {
                let a: args::ask = psio::from_pssz(&call.body).map_err(bad)?;
                if a.question.choices.is_empty() {
                    return Err(anyhow!("a question has choices"));
                }
                // The person whose view's open request led to the question.
                // Nobody's (the plugin serves no request) is asked of
                // nobody, with a broker of its own too, and `--yes` is not
                // an answer to it.
                let seat = self.terminal_that_asked(call.root);
                match &self.unattended_of(seat) {
                    // `--yes` is the user's word given beforehand: the
                    // first choice of a question is the one that agrees.
                    Some(unattended) if unattended.approve => {
                        crate::dev_log(&format!(
                            "{} asks: {} (answered by --yes: {})",
                            call.app, a.question.title, a.question.choices[0]
                        ));
                        self.broker.host_reply(id, OK, psio::to_pssz(&0u32));
                        return Ok(());
                    }
                    // Nobody's (no terminal's view asked for what led to
                    // this, or that terminal left): the host's own
                    // refusal, not the user's "no".
                    Some(_) if seat.is_none() => {
                        return Err(anyhow!(
                            "{}",
                            no_terminal(format!(
                                "nobody is here to be asked: {}",
                                a.question.title
                            ))
                        ))
                    }
                    // A script's (`psicl call` without `--yes`).
                    Some(_) => {
                        return Err(anyhow!(
                            "declined: nobody is here to be asked: {}",
                            a.question.title
                        ))
                    }
                    None => {}
                }
                let mut lines: Vec<String> = a.question.text.lines().map(str::to_string).collect();
                if call.origin != call.app {
                    // Whose view started what led to the question.
                    lines.push(format!("(asked while you are in the app {})", call.origin));
                }
                self.ask(
                    seat,
                    Question {
                        app: call.app.clone(),
                        title: a.question.title,
                        lines,
                        kind: QuestionKind::Ask {
                            call: id,
                            choices: a.question.choices,
                        },
                    },
                );
            }
            // What accounts are called (`psibase_client_plugin::names`
            // has the rule every host answers by). A readable number and
            // one whose spelling THIS APP's askings brought before need no
            // request: answered here. More than 64 are refused, and nothing
            // is asked. Otherwise ONE read of the Accounts service, as the
            // signed-in user and at the session's floor like every read.
            "account_names" => {
                let a: args::account_names = psio::from_pssz(&call.body).map_err(bad)?;
                // (Said with nobody to answer: nothing is read.)
                if call.notification {
                    return Ok(());
                }
                let asked = self
                    .names
                    .ask(&call.app, &a.numbers)
                    .map_err(|why| anyhow!("{why}"))?;
                if asked.unknown().is_empty() {
                    let names = self
                        .names
                        .answer(&call.app, asked, &[])
                        .map_err(|why| anyhow!("{why}"))?;
                    self.broker.host_reply(id, OK, psio::to_pssz(&names));
                } else {
                    self.read_names(call, asked.unknown().to_vec(), NamingOf::Names(asked));
                }
            }
            // The account a person means by a name they typed: its number
            // where a row is stored under exactly that spelling, none
            // otherwise. Text that is no name is none with nothing asked;
            // a name is one read each time (nothing of it is kept).
            "account_of" => {
                let a: args::account_of = psio::from_pssz(&call.body).map_err(bad)?;
                if call.notification {
                    return Ok(());
                }
                match names::typed_number(&a.spelling) {
                    None => self.broker.host_reply(id, OK, psio::to_pssz(&None::<u64>)),
                    Some(number) => {
                        self.read_names(call, vec![number], NamingOf::Spelling(a.spelling));
                    }
                }
            }
            // WHICH CODE CHECKS A KEY (gofractally/psibase#3275;
            // `doc/src/specifications/app-architecture/client-plugins/hosts.md`,
            // "Which code checks a key"): the body of the node's
            // `GET /common/checkers`, as bytes, for a client plugin, which
            // reads only its own service's doors and cannot ask for it.
            //   - NOTHING OF THE CALL IS READ: its body is not parsed, so
            //     one that says anything, or that cannot be read at all,
            //     changes neither what is asked nor what is answered.
            //   - ONE REQUEST FOR EACH CALL, to transact's host, as nobody,
            //     and NOTHING IS KEPT: the code an account holds may be
            //     replaced at any block, so the next call asks again
            //     ([`Node::checkers_asked`], the request a signing makes).
            //   - ONLY THE LIST IS AN ANSWER, given as it came and not read
            //     here; anything else fails the call ([`key_checkers_answer`]).
            //   - Any client plugin may call it. It is a read of its app's,
            //     and this host makes no app wait for its failed reads
            //     (only for subscriptions that came to nothing): there is
            //     no count for it to be in. A view does not have it.
            //   - It gives nothing to write with: what a claim names is
            //     decided where a transaction leaves (`push`), as before.
            //   - Said with nobody to answer, nothing is read.
            "key_checkers" => {
                if call.notification {
                    return Ok(());
                }
                let (node, tx) = (self.node.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let result = key_checkers_answer(node.checkers_asked().await);
                    let _ = tx.send(Msg::Done { id, result });
                });
            }
            "sleep" => {
                let a: args::sleep = psio::from_pssz(&call.body).map_err(bad)?;
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(a.ms.min(60_000) as u64)).await;
                    let _ = tx.send(Msg::Done {
                        id,
                        result: Ok(vec![]),
                    });
                });
            }
            "table_get" => {
                // The broker read and bounded it before handing it out: no bound is repeated here.
                let a: args::table_get = psio::from_pssz(&call.body).map_err(bad)?;
                // (What the store itself refuses is the call's error.)
                let row = self
                    .tables_of(&call.app)
                    .store
                    .get(&a.table, &a.key)
                    .map_err(|e| anyhow!("{e}"))?;
                self.broker.host_reply(id, OK, psio::to_pssz(&row));
            }
            "table_scan" => {
                let a: args::table_scan = psio::from_pssz(&call.body).map_err(bad)?;
                let page = self
                    .tables_of(&call.app)
                    .store
                    .scan(&a.table, &a.page)
                    .map_err(|e| anyhow!("{e}"))?;
                self.broker.host_reply(id, OK, psio::to_pssz(&page));
            }
            "table_apply" => {
                let a: args::table_apply = psio::from_pssz(&call.body).map_err(bad)?;
                // Another psicl of the same user may write the same file:
                // a group of writes is applied to what the file holds NOW,
                // under a lock, so a conditional write sees the other's.
                let path = self.tables_of(&call.app).path.clone();
                let lock = lock_file(&path)?;
                let tables = self.tables_of(&call.app);
                let applied = tables.store.apply(&a.writes).map_err(|e| anyhow!("{e}"))?;
                if applied {
                    write_private(&tables.path, &psio::to_pssz(&tables.store))?;
                }
                drop(lock);
                self.broker.host_reply(id, OK, psio::to_pssz(&applied));
            }
            // THE USER'S KEY IN THE APP WHOSE PLUGIN ASKS ([`crate::appkeys`]).
            // The broker decided whose key in which app (`app_keys`: its
            // own stamp, once); the vault process has the account's key
            // roots IN ITS MEMORY and answers a secret a box, or a
            // signature a digest. A vault process that does not hold them
            // (it started after the sign-in that handed them over) says
            // so, and the plugin is told to sign in through the browser
            // again: no passphrase brings them back.
            // (`app_pub`, `app_xpub`: the PUBLIC key of one of the app's own keys, from the master the vault
            // process was handed with the roots.)
            // (`app_publish`: this terminal publishes nothing; the browser does, with the user's next transaction there.)
            "app_publish" => {
                self.broker.host_reply(
                    id,
                    OK,
                    psio::to_pssz(&psibase_client_plugin::host::published::NO_VAULT),
                );
            }
            // Safety: the broker decided that the call is a sealed run (`sealed_run_call`): a plugin's, for
            // its own app, with somebody signed in. For whose app and whose account it runs is the broker's
            // word; no argument names either ([`crate::sealed_modules`]).
            psibase_broker::broker::SEALED_RUN | psibase_broker::broker::SEALED_RUN_SHARED => {
                let (apps, vault, tx) = (self.apps.clone(), self.vault.clone(), self.tx.clone());
                let user = self.broker.user().to_string();
                std::thread::spawn(move || {
                    let result = crate::sealed_modules::run(&apps, &vault, &user, &call)
                        .map_err(|why| anyhow!("{why}"));
                    let _ = tx.send(Msg::Done { id, result });
                });
            }
            // AN APP'S OWN DATA OF THE USER, SEALED OR OPENED (`app_seal`, `app_open`): the same way. Bytes go
            // back to the module; nothing key-like ever enters a view's or a plugin's wasm.
            method if crate::appkeys::OF_THE_VAULT.contains(&method) => {
                let answer = crate::appkeys::supervised(&mut self.broker, &self.vault, method, id)
                    .map_err(|why| anyhow!("{why}"))?;
                self.broker.host_reply(id, OK, answer);
            }
            // A REQUEST TO A HOST OUTSIDE THE NETWORK ([`crate::outside`];
            // gofractally/psibase#2456). THE RULE, as every host keeps it:
            //   - only inside a call a VIEW started (`root`): a
            //     subscription's update, a timer and an event have none;
            //   - the host must be on the USER's list for (the view's app,
            //     the app whose plugin asks, the host), exactly as written;
            //   - not on the list: the user is asked HERE, in psicl's own
            //     words, at the terminal whose view's request led to it; a
            //     yes is remembered. Nobody there to ask (a script, `--yes`
            //     or not: it answers a plugin's questions, not this one):
            //     refused, with the kind that says the three.
            "outside" => {
                let a: args::outside = psio::from_pssz(&call.body).map_err(bad)?;
                if call.root == 0 {
                    return Err(anyhow!("{}", failure(kind::HOST, "an outside host is contacted only for what a view asked: no view asked for this")));
                }
                if self.user.is_empty() {
                    return Err(anyhow!("{}", failure(kind::NOT_SIGNED_IN, "sign in first")));
                }
                if let Some(fault) = crate::outside::request_fault(&a.host, &a.request) {
                    return Err(anyhow!("{}", failure(kind::HOST, fault)));
                }
                let (app, via) = (call.origin.clone(), call.app.clone());
                if crate::outside::List::of(&self.home, &self.chain, &self.user)
                    .has(&app, &via, &a.host)
                {
                    self.outside_request(id, a.host, a.request);
                    return Ok(());
                }
                let seat = self.whose(call.root);
                if self.unattended_of(seat).is_some() {
                    return Err(anyhow!(
                        "{}",
                        crate::outside::not_allowed(&app, &via, &a.host)
                    ));
                }
                self.ask(seat, Question {
                    app: app.clone(),
                    title: format!("Allow {}?", crate::outside::allowance_text(&app, &via, &a.host, "to contact")),
                    lines: vec![
                        crate::outside::ALLOWING_MEANS.to_string(),
                        format!("Requests go to https://{} and nowhere else, with nothing of this network's in them.", a.host),
                    ],
                    kind: QuestionKind::Outside { call: id, app, via, host: a.host, request: a.request },
                });
            }
            // The user's own files ([`crate::files`]): the chooser is
            // psicl's, shown at the terminal whose view's request led
            // here, and only for a request the app's OWN view started.
            "pick_files" | "save_file" => {
                if call.origin != call.app {
                    return Err(anyhow!(
                        "a chooser of files is shown only for a request the app's own view started"
                    ));
                }
                // (A plugin that serves no request has `origin` its own app
                // all the same: the request is looked for here. Without one
                // nobody is shown a chooser, and what a person named on the
                // command line stays for the request they made.)
                let seat = self.terminal_that_asked(call.root);
                let pick = call.method == "pick_files";
                let (kind, title) = if pick {
                    let a: args::pick_files = psio::from_pssz(&call.body).map_err(bad)?;
                    if !a.options.files && !a.options.folders {
                        return Err(anyhow!(
                            "pick_files: neither files nor folders can be chosen"
                        ));
                    }
                    // Named on the command line: chosen already.
                    if let Some(given) = seat
                        .and_then(|seat| self.terminals.get_mut(&seat))
                        .and_then(|terminal| terminal.given_files.take())
                    {
                        if given.len() > 1 && !a.options.multiple {
                            return Err(anyhow!(
                                "one is asked for, and {} were named",
                                given.len()
                            ));
                        }
                        let picked = self.grants.grant(
                            &call.app,
                            &given,
                            a.options.files,
                            a.options.folders,
                            false,
                        )?;
                        self.broker.host_reply(id, OK, psio::to_pssz(&picked));
                        return Ok(());
                    }
                    let title = a.options.title.clone();
                    (
                        QuestionKind::Pick {
                            call: id,
                            options: a.options,
                        },
                        title,
                    )
                } else {
                    let a: args::save_file = psio::from_pssz(&call.body).map_err(bad)?;
                    if let Some(given) = seat
                        .and_then(|seat| self.terminals.get_mut(&seat))
                        .and_then(|terminal| terminal.given_save.take())
                    {
                        // (`-o <folder>`: in it, under the name proposed.)
                        let given = if given.is_dir() {
                            given.join(
                                std::path::Path::new(&a.suggested_name)
                                    .file_name()
                                    .unwrap_or_default(),
                            )
                        } else {
                            given
                        };
                        let kept = self.grants.grant_save(&call.app, &given)?;
                        self.broker.host_reply(id, OK, psio::to_pssz(&Some(kept)));
                        return Ok(());
                    }
                    (
                        QuestionKind::Save {
                            call: id,
                            name: a.suggested_name,
                        },
                        "where to keep a file".to_string(),
                    )
                };
                // Nobody is at a screen (a script, or nobody's request):
                // the host's own refusal; nothing was chosen by anybody.
                if !seat
                    .and_then(|seat| self.terminals.get(&seat))
                    .is_some_and(|terminal| terminal.can_present)
                {
                    let what = if pick {
                        "choose a file: name it on the command line"
                    } else {
                        "say where to keep the file: name the place with -o"
                    };
                    return Err(anyhow!(
                        "{}",
                        no_terminal(format!("nobody is here to {what}"))
                    ));
                }
                let title = if title.is_empty() {
                    "your files".to_string()
                } else {
                    title
                };
                self.ask(
                    seat,
                    Question {
                        app: call.app.clone(),
                        title,
                        lines: Vec::new(),
                        kind,
                    },
                );
            }
            "file_info" => {
                let a: args::file_info = psio::from_pssz(&call.body).map_err(bad)?;
                let info = self.grants.info(&call.app, a.handle)?;
                self.broker.host_reply(id, OK, psio::to_pssz(&info));
            }
            "read_file" => {
                let a: args::read_file = psio::from_pssz(&call.body).map_err(bad)?;
                let bytes = self.grants.read(&call.app, a.handle, a.offset, a.length)?;
                self.broker.host_reply(id, OK, psio::to_pssz(&bytes));
            }
            "write_file" => {
                let a: args::write_file = psio::from_pssz(&call.body).map_err(bad)?;
                self.grants.write(&call.app, a.handle, a.offset, &a.bytes)?;
                self.broker.host_reply(id, OK, vec![]);
            }
            "finish_file" => {
                let a: args::finish_file = psio::from_pssz(&call.body).map_err(bad)?;
                self.grants.finish(&call.app, a.handle)?;
                self.broker.host_reply(id, OK, vec![]);
            }
            // In the runtime's own form for a name nobody answers to, so
            // that a plugin built for a newer host can tell
            // (`Error::is_unknown_method`) and fall back.
            other => {
                return Err(anyhow!(
                    "{}",
                    psibase_client_plugin::Error::unknown_method(other)
                ))
            }
        }
        Ok(())
    }

    /// Asks the Accounts service for the stored spellings of `numbers`,
    /// which a plugin's `account_names` or `account_of` (`call`) waits
    /// for: one request, whose answer comes as [`Msg::Names`] for that
    /// call. The query's text goes to the service as it is
    /// ([`Node::read_text_as_is`]): what the session knows of services'
    /// doors, which all apps share, is neither used nor added to, so the
    /// request is the same whichever app it is for.
    ///
    /// IT IS A READ MADE FOR A PLUGIN, AND GOES THE ROAD OF A PLUGIN'S
    /// READ (gofractally/psibase#3499): at the session's floor, with a
    /// read's own client ([`Driver::a_reads_client`]: the token as it is
    /// now, and whether nobody is signed in), and kept with the call as it
    /// was made and the token it went with ([`Naming`]). An answer that
    /// says the sign-in is not taken is then renewed for, and the call
    /// made again ([`Driver::read_answered`]).
    fn read_names(&mut self, call: HostCall, numbers: Vec<u64>, what: NamingOf) {
        let (node, tx, id) = (self.a_reads_client(), self.tx.clone(), call.id);
        let naming = Naming {
            app: call.app.clone(),
            numbers,
            at_least: self.floor(self.whose(call.root)),
            what,
            carried: node.token.get(),
            call,
        };
        let (query, at_least) = (names::names_query(&naming.numbers), naming.at_least);
        self.naming.insert(id, naming);
        tokio::spawn(async move {
            let said = answer_at_least(
                names::ACCOUNTS,
                at_least,
                "the session's own last transaction, or --at-least-block",
                || node.read_text_as_is(names::ACCOUNTS, &query),
            )
            .await
            .and_then(|answer| names_said(&answer.body));
            let _ = tx.send(Msg::Names { id, said });
        });
    }

    /// The packed answer to the call `naming` was, given what the node
    /// said for its numbers.
    fn named(&mut self, naming: Naming, said: &[Option<String>]) -> Result<Vec<u8>> {
        match naming.what {
            NamingOf::Names(asked) => self
                .names
                .answer(&naming.app, asked, said)
                .map(|names| psio::to_pssz(&names)),
            NamingOf::Spelling(spelling) => {
                names::account_of_answer(&spelling, naming.numbers[0], said)
                    .map(|number| psio::to_pssz(&number))
            }
        }
        .map_err(|why| anyhow!("{why}"))
    }

    /// A running module is no longer what its app has. A client plugin is
    /// started again from the new bytes: a new instance, which gets its
    /// `login` and rebuilds what it holds from the node (linear memory is
    /// a cache; its persistent tables are the host's and stay). What the
    /// old instance was asked fails with `instance-ended`; what it had
    /// asked for is forgotten, and its subscriptions are ended at the
    /// node. The terminal is told, and starts the app's view again so
    /// that it reads everything anew. A view that changed is started again
    /// by the terminal.
    fn module_changed(&mut self, app: &str, file: &str) {
        if file != crate::apps::PLUGIN_FILE {
            crate::dev_log(&format!(
                "{app}: its view changed on the network: it is started again"
            ));
            for terminal in self.terminals.values_mut() {
                terminal.restarted.push_back((app.to_string(), false));
            }
            return;
        }
        if !self.broker.has(app) {
            return;
        }
        // Another module: what the chain says of the app's package is read again.
        self.broker.forget_allowed_verifiers(app);
        let started = self.plugin(app).and_then(|code| code.start());
        match started {
            Ok(module) => {
                crate::dev_log(&format!(
                    "{app}: its client plugin changed on the network: it is started again"
                ));
                self.broker.add_plugin(app, Box::new(module));
                let ended: Vec<u32> = self
                    .subs
                    .iter()
                    .filter(|(_, s)| !self.broker.is_open(s.call))
                    .map(|(sub, _)| *sub)
                    .collect();
                for sub in ended {
                    self.subs.remove(&sub);
                    if let Some(socket) = &self.socket {
                        let _ = socket.send(events::Command::Unsubscribe { sub });
                    }
                }
                for terminal in self.terminals.values_mut() {
                    terminal.restarted.push_back((app.to_string(), true));
                }
            }
            // What runs keeps running; asked again at the next check.
            Err(error) => crate::dev_log(&format!(
                "{app}: its client plugin changed, and the new one does not start: {error:#}"
            )),
        }
    }

    /// The block no read of this session is answered below: what was
    /// asked for (`--at-least-block`), and the block of the session's own
    /// last applied transaction (where the node named none: the block its
    /// reply was of). A client reads its own writes: an answer
    /// the node gives as of an earlier block (another node's, or one that
    /// was on its way) is asked for again, whichever plugin reads.
    /// `seat`: whose read it is (`--at-least-block` is a terminal's).
    fn floor(&self, seat: Option<SeatId>) -> u32 {
        self.at_least_of(seat).max(
            self.last_applied
                .as_ref()
                .map_or(0, |applied| applied.block.number),
        )
    }

    /// The block a transaction of this session is to be tried at or after
    /// (`after` of a push): the block this client's state is of. That is
    /// the session's floor (its own last applied transaction, or
    /// `--at-least-block`) and the highest block the node itself has told
    /// this client of on the event socket (an answer, events, the head):
    /// a transaction made from what an event of block N showed must not
    /// be trial-run against block N - 1. NOTHING a view or a plugin
    /// supplies is part of it: `floor()` is the node's reply to this
    /// session's own push and the command line (`--at-least-block`, in a
    /// broker process the hello of the terminal whose transaction it
    /// is: `seat`), `told_of` is written only
    /// from the event socket's messages, and the block a plugin names for
    /// a read (`read_at`) is used for that read alone and kept nowhere.
    /// None: nothing is known yet, or
    /// there is no account's session at the node (a node holds a
    /// transaction only for one, and refuses `after` without it).
    fn push_after(&self, seat: Option<SeatId>) -> Option<u32> {
        // (An account's session: a token of the node's AND somebody signed
        // in. A guest's token is no account's, and a node refuses `after`
        // from one, 401.)
        push_after(
            self.floor(seat),
            self.told_of,
            self.node.has_session() && !self.user.is_empty(),
        )
    }

    // -----------------------------------------------------------------
    // A subscription that came to nothing: THE BROWSER HOST'S RULE
    // (packages/user/Supervisor/ui/src/host/host.ts: `letGo`, `recordEnds`,
    // `subFailed`, `retryAfter`, `due`, `passOn`, `moment`, `momentFor`,
    // `quiet`): what is counted, the row, what ends the two, which of the
    // app's next ones are held, the wait, and that only a moment after
    // the wait passes a held one on.
    //
    // NOTHING HERE IS SCHEDULED: no timer passes a HELD subscription on.
    // TWO CLOCKS OF THIS HOST STILL ASK THE NODE FOR A SUBSCRIPTION, and a
    // hold stops neither: one whose answer was of a block below the floor
    // is asked for again 300 ms later, up to 34 times ([`ASK_AGAIN`]); and
    // the event socket connects again by itself after a lost connection,
    // on its own pause, and asks for what was subscribed to meanwhile
    // (`events`: at the drop every subscription it had is over, and of
    // those made during the pause the newest of each service is kept for
    // the next connection).
    //
    // WHERE THIS HOST DIFFERS FROM THE BROWSER HOST (each as it is here,
    // and there):
    //   - WHAT ENDS THE RECORD IS THE SAME in both: a subscription FIRST
    //     answered after the app's last failure (strictly later) and
    //     kept since ([`KEPT_MS`]), and none while a call of the app's
    //     is held that is still waited for
    //     ([`Driver::ends_the_record`]; there `recordEnds`). AND WHERE A
    //     HOST LOOKS: when the chain's head moves, when a plugin lets go
    //     of one, and when one ends at the socket
    //     ([`Driver::socket_event`]; there `ended`). In neither is one
    //     that ends at the socket counted as short-lived.
    //   - THE HEAD'S LOOK differs in its order. Here every subscription
    //     on the list is asked before any plugin hears of that head.
    //     There each is asked when its turn comes, if it is still
    //     followed then: a plugin that heard of the head a turn before
    //     may have let go of another, or subscribed anew.
    //   - WITH TWO CALLS HELD, a moment here passes both on before the
    //     socket's word of the first is heard (it comes with a later
    //     step of the driver: [`Driver::pass_on`]): where the first
    //     takes the place of one that was answered after the record
    //     and kept, the record ends. There the first's query goes to
    //     the socket in the moment's own turn where nothing is left to
    //     make ready for it, and the second is still held when that
    //     one ends: the record stays.
    //   - Each question of a let-go reads the clock ([`Driver::let_go`]:
    //     whether it ends the record, whether it was kept, when the
    //     row's entry is made); there ONE reading judges all three.
    //   - An answer that cannot be read with what its query was compiled
    //     with is counted, the first such answer too
    //     ([`Driver::socket_event`]); there the first such answer of an
    //     app's goes free and the second in a row is counted. Both fail
    //     that call with the kind `refused` and forget the schema.
    //   - A subscription that ends because the network no longer takes
    //     the sign-in it went with is counted (`renewal`: `ended`); there
    //     a subscription the socket ended counts nothing.
    //   - No step loads account names for a subscription's answer; there
    //     one whose names could not be loaded is counted.
    //   - "Could not be made ready" is a request for the service's door
    //     that ended with no answer, where its asker still waits
    //     (`renewal`: `not_answered`); a question about the schema,
    //     which is read and not subscribed to, is failed and counts
    //     nothing ([`Driver::plugin_call`]). There a schema that could
    //     not be asked for fails nothing (the query goes on as text),
    //     and the one query the compile step fails, and counts, is a
    //     question about the schema. (In both, text the schema held
    //     lacks goes on as text.)
    //   - A subscription its plugin LET GO OF WHILE IT WAS MADE READY
    //     counts nothing, whatever the request for its door comes to:
    //     only one whose asker still waits is counted (`renewal`:
    //     `not_answered`). There the compile step's failure is counted
    //     whether or not anybody still waits for that call.
    //   - A guest's is failed and counted only where the client holds a
    //     token of the node's ([`Driver::plugin_call`]: `subscribe`);
    //     there whenever nobody is signed in.
    //   - Where a plugin's instance ends ([`Driver::module_changed`]) the
    //     app's record stays (so the new instance's subscriptions are
    //     held where it was not passed on yet), and its held calls stay
    //     until a moment of the app's passes on, where they are dropped
    //     (nobody waits for them: they are not said, keep no record
    //     standing and end no command); there the record, what was held
    //     and what was passed on are dropped with the instance.
    //   - A moment is a key or the pointer passed to the app's view, the
    //     view opened or brought to the front, or a command's call
    //     ([`Driver::moment`]); a view's own call is none. There a page's
    //     own call of its plugin is one: that host cannot see a press.
    //   - A moment moves no socket: after the wait it ends the stop that
    //     a sign-in which could not be made left at it, and begins
    //     nothing ([`THE_SOCKETS_SIGN_IN`]). There it also has the event
    //     socket ask again where the node had no place for it.
    //   - The hold is said on a terminal's bar, for the app in front, and
    //     only while the socket's word is "live": nothing is said of a
    //     hold before there is a socket ([`Driver::said_to`]). There each
    //     page of the app is told, each change once, also before there is
    //     a socket. The reason's words differ too ([`HELD_REASON`]).
    //   - One that was passed on is said until an answer that can be read
    //     comes, or its call is no longer open ([`Driver::quiet`]); there
    //     until any answer to its call, or its let-go.
    //   - "Is it held" is asked when the call arrives and again when it
    //     comes back with its door; there before the query is compiled
    //     and again before it is sent.
    //   - An answer of a block below the floor is asked for again on a
    //     clock, as said above; there the head is awaited BEFORE the
    //     query is sent (on a timer too), and it is sent once.
    //   - Answers are handed to a plugin as they come, and none is held
    //     back or handed over later. What goes between the modules and
    //     the host is carried in bursts of at most the broker's most of
    //     a pass in turns, and a step whose burst carried anything waits
    //     for nothing and is over, one burst a step, also where that
    //     burst left no work; where it left work the step first gives
    //     the thread up once ([`Driver::burst`], [`Driver::step`]). A
    //     key, a terminal's leaving, the socket and a timer are taken
    //     before the next step's burst, each attached terminal's turn
    //     carries one burst more at the least, and nothing is paced.
    //     There, past 200 with no turn in between, each further one is
    //     handed over 50 ms later.
    //   - A command of a run stands in for a view, and ends at once where
    //     only a held subscription is left ([`Driver::not_live`]: a
    //     subscription that was sent and not yet answered is waited for;
    //     one that was answered is not); a browser has no such thing.
    //   - NO MOST OF ITS OWN is kept here: nothing counts what a plugin
    //     asked of the node with nobody acting, and an app is held only
    //     by its record ([`Driver::held_now`]). There the subscribe
    //     queries handed to the socket since the person's last moment
    //     for the app are counted, and at the figure (`MOST_UNATTENDED`)
    //     the app is held as after a refusal.

    /// Whether a subscription was answered and has been kept for
    /// [`KEPT_MS`] SINCE ITS FIRST ANSWER: it was of use to its plugin.
    /// One measure, at a let-go and at the look that ends a record: one
    /// that stood long and was answered again a moment ago was kept.
    fn kept_long(&self, sub: &Sub) -> bool {
        sub.at
            .is_some_and(|at| self.now().saturating_sub(at) >= KEPT_MS)
    }

    /// WHETHER `sub` ENDS ITS APP'S RECORD OF WHAT CAME TO NOTHING (the row
    /// and the count go together: where the record ends, both end). Looked
    /// at when the chain's head moves, for every subscription there is;
    /// when a subscription is let go of; and when one ends at the event
    /// socket, before it leaves the list ([`Driver::socket_event`]). Only
    /// the record of the subscription's OWN app is looked at.
    ///
    /// ONLY ONE ANSWERED AFTER THE FAILURE DOES: its FIRST answer came
    /// later than the record's last failure (strictly, by the driver's
    /// clock), and it has been kept for [`KEPT_MS`] since that answer. One
    /// that stood before the failure says nothing of what failed after
    /// it, however long it stood; and an answer that comes again for it
    /// is no first answer.
    /// (One that was asked for before the failure and first answered after
    /// it is one answered after the failure.)
    ///
    /// AND NOT WHILE A CALL OF THAT APP'S IS HELD that somebody still
    /// waits for: what is held was not asked for yet, so nothing is known
    /// of it. (A held call whose asker ended keeps nothing: nobody waits
    /// for it. Nor does a held call of another app's.)
    ///
    /// So THE WAIT IS A FLOOR ([`Driver::wait_of`]) for what is held:
    /// while a call of the app's is held, nothing but the moment that
    /// passes it on takes the record away, whatever stands beside it and
    /// however often the head moves.
    fn ends_the_record(&self, sub: &Sub) -> bool {
        let Some(failed) = self.failed_subs.get(&sub.app) else {
            return false;
        };
        let Some(first) = sub.at else {
            return false;
        };
        let after = first > failed.at;
        let held = self
            .held
            .iter()
            .any(|(id, (call, _))| call.app == sub.app && self.broker.is_open(*id));
        after && self.kept_long(sub) && !held
    }

    /// THE PLUGIN LET GO OF A SUBSCRIPTION. One it lets go of as soon as it
    /// was answered says ONE thing: THAT QUERY's answer was not what the
    /// plugin keeps. So THE SAME QUERY, asked again by that app, is held
    /// ([`Driver::held_now`]) like the next one after a refusal: without
    /// this a plugin that keeps its subscription up asks again at once, for
    /// ever, with a request to the node in each turn.
    ///
    /// A DIFFERENT QUERY IS NOT HELD FOR IT: it is another question, and is
    /// asked for at once. A plugin that keeps ONE subscription for all it
    /// follows opens it anew, wider, each time a view asks for one more
    /// part, and lets go of the one before, answered a moment ago and of
    /// use (gofractally/psibase#2996: held for that, the wider one was
    /// never asked for, and a page stood still, said to be live).
    ///
    /// THE ROW HAS A BOUND: at [`SHORT_ROW`] in a row the app's next
    /// subscriptions are held whatever they ask, like after a refusal.
    /// (While a failure that holds every query of the app's still waits
    /// for its moment, a short-lived one changes nothing of that.)
    ///
    /// ONE THAT WAS KEPT ([`KEPT_MS`]) IS NO SHORT-LIVED ONE. Where it was
    /// first answered after the app's last failure, and no call of the
    /// app's is held, it is the end of the row and of the count
    /// ([`Driver::ends_the_record`]). Where not (it stood before the
    /// failure, or a call is held), letting go of it CHANGES NOTHING: the
    /// record is as it was, and nothing is counted.
    ///
    /// THE WAIT ([`Driver::wait_of`]) GROWS WITH WHAT WAS HELD AND CAME TO
    /// NOTHING AGAIN: the first of a row counts, and so does a query let go
    /// of that was let go of before in this row (the loop: 2 s, 4 s, ...),
    /// and one after a failure that held them all. A replacement by a
    /// query not yet let go of in the row does not lengthen it.
    ///
    /// ONE LET GO OF BEFORE ANY ANSWER COUNTS NOTHING: nothing is known of
    /// its answer. Nor does the chain's head, which asks no service.
    fn let_go(&mut self, sub: &Sub) {
        if sub.at.is_none() {
            return;
        }
        if self.ends_the_record(sub) {
            self.failed_subs.remove(&sub.app);
            return;
        }
        if self.kept_long(sub) {
            return;
        }
        let before = self.failed_subs.remove(&sub.app);
        let short = before.as_ref().map_or(0, |before| before.short) + 1;
        let all = short >= SHORT_ROW
            || before
                .as_ref()
                .is_some_and(|before| !before.passed && before.same.is_none());
        let grows = before.as_ref().map_or(true, |before| {
            before
                .same
                .as_ref()
                .map_or(true, |same| same.contains(&sub.request))
        });
        let count = before.as_ref().map_or(0, |before| before.count) + u32::from(grows);
        let same = (!all).then(|| {
            let mut same = before.and_then(|before| before.same).unwrap_or_default();
            same.insert(sub.request.clone());
            same
        });
        self.failed_subs.insert(
            sub.app.clone(),
            Failed {
                count,
                at: self.now(),
                passed: false,
                short,
                same,
            },
        );
    }

    /// A subscription of `app`'s came to nothing that its plugin did not
    /// let go of itself (the node refused it; its query could not be made
    /// ready; its answer could not be read with what its query was
    /// compiled with; nobody is signed in; the network no longer takes the
    /// sign-in it went with): counted, and from now EVERY subscription of
    /// the app's is held ([`Driver::held_now`]), whatever it asks. (Under
    /// [`THE_SOCKETS_SIGN_IN`], what came to nothing is a sign-in for the
    /// event socket, and what is held back is the next one.)
    fn sub_failed(&mut self, app: &str) {
        let before = self.failed_subs.get(app);
        let failed = Failed {
            count: before.map_or(0, |before| before.count) + 1,
            at: self.now(),
            passed: false,
            short: before.map_or(0, |before| before.short),
            same: None,
        };
        self.failed_subs.insert(app.to_string(), failed);
    }

    /// THE WAIT of an app whose subscriptions keep coming to nothing: how
    /// long from now (milliseconds) before a moment of the app passes its
    /// subscriptions on: 2 s after one, doubling, a minute at most, from
    /// the last. A BOUND on what moments cause, NOT A TIMER: nothing is
    /// scheduled for it, and nothing happens when it is over.
    fn wait_of(&self, app: &str) -> u64 {
        let Some(failed) = self.failed_subs.get(app) else {
            return 0;
        };
        let wait = (1000u64 << failed.count.min(6)).min(60_000);
        wait.saturating_sub(self.now().saturating_sub(failed.at))
    }

    /// WHETHER A SUBSCRIPTION OF `app`'S THAT ASKS `asks` IS HELD NOW. After
    /// one of the app's came to nothing, until a moment of the app that
    /// comes after the wait ([`Driver::pass_on`]):
    ///   - after one the node refused, one whose query could not be made
    ///     ready, one whose answer could not be read, a guest's, one the
    ///     sign-in's end took with it, and at the bound of a row of
    ///     short-lived ones ([`SHORT_ROW`]): WHATEVER IT ASKS;
    ///   - after one its plugin let go of as soon as it was answered
    ///     ([`Driver::let_go`]): ONLY IF IT ASKS THE SAME AGAIN.
    ///
    /// AN APP WHOSE SUBSCRIPTION FAILED IS NOT ASKED FOR AGAIN BECAUSE TIME
    /// PASSED. A plugin that keeps its subscription up subscribes again the
    /// moment one ends. Passed on by a timer, that next one has the node
    /// asked again and again for as long as the app runs, whatever the
    /// refusal was: a poll. So it is held instead: its call stays open, its
    /// plugin is told nothing new, and no timer is set. It is passed on
    /// when a person is there for the answer, and the wait is the least
    /// time between two such askings. HELD FROM THE FAILURE ON, whenever
    /// the next one comes, for as long as the record stands: also one a
    /// plugin makes after the wait is over, on a pause of its own, for the
    /// clock alone passes nothing on, and neither does the chain's head
    /// while what stands of the app's stood before the failure. (The
    /// record ends without a moment only where a subscription of the
    /// app's was first answered AFTER the failure and kept meanwhile, and
    /// no call of the app's is held: [`Driver::ends_the_record`].) THE TWO
    /// LOOPS do not turn (a query refused, and one answered and let go of
    /// at once): each is failed, its plugin subscribes again at once, and
    /// that one is held: one turn.
    fn held_now(&self, app: &str, asks: &Asks) -> bool {
        self.failed_subs.get(app).is_some_and(|failed| {
            !failed.passed
                && failed
                    .same
                    .as_ref()
                    .map_or(true, |same| same.contains(asks))
        })
    }

    /// A MOMENT OF `app` ([`Driver::moment`]). Where a subscription of the
    /// app's came to nothing and THE WAIT SINCE IS OVER, its subscriptions
    /// that are held are passed on (each call is made again), and from here
    /// they are no longer held (the next that comes to nothing holds them
    /// again): so what this moment causes is asked for too. A MOMENT INSIDE
    /// THE WAIT does nothing, and schedules nothing: the next moment after
    /// the wait does. (An app with no record has no held call that
    /// somebody waits for: its record ends only where none is,
    /// [`Driver::ends_the_record`].)
    ///
    /// EVERY CALL OF THE APP'S THAT IS HELD IS PASSED ON HERE, in this
    /// turn, each when its turn comes. What the event socket says of them
    /// (a query that went to it took an earlier one's place) is heard
    /// with a later step of the driver: by then none of them is held. So
    /// a moment's passing on is ONE event for the record, however many
    /// calls it passed on ([`Driver::socket_event`], where one ends).
    fn pass_on(&mut self, app: &str) {
        if self
            .failed_subs
            .get(app)
            .is_some_and(|failed| !failed.passed)
        {
            if self.wait_of(app) > 0 {
                return;
            }
            if let Some(failed) = self.failed_subs.get_mut(app) {
                failed.passed = true;
            }
        }
        // (Of those passed on at an earlier moment, the ones that were
        // failed or let go of since are waited for no more.)
        let broker = &self.broker;
        self.passed_on.retain(|id, _| broker.is_open(*id));
        // (Those held NOW, each if it still is when its turn comes: a
        // plugin that is answered may let go of another in the same turn.)
        let held: Vec<u64> = self
            .held
            .iter()
            .filter(|(_, (call, _))| call.app == app)
            .map(|(id, _)| *id)
            .collect();
        for id in held {
            let Some((call, door)) = self.held.remove(&id) else {
                continue;
            };
            // (Its asker may have ended meanwhile: nobody waits for it.)
            if !self.broker.is_open(id) {
                continue;
            }
            crate::dev_log(&format!("{app}: its held subscription is passed on"));
            self.passed_on.insert(id, app.to_string());
            self.passing = Some(id);
            self.plugin_asks(call, door);
            self.passing = None;
            self.settle();
        }
    }

    /// THE APPS A MOMENT OF `app`'S VIEW IS ONE FOR: `app`, and EVERY APP
    /// THAT HAS NO VIEW OF ITS OWN HERE (none open at any terminal, and no
    /// command of this run that stands in for it: [`Driver::view_open`])
    /// and has something waiting for a moment. Such an app's plugin runs
    /// because ANOTHER app's plugin addressed it: a person uses it through
    /// the views of the apps that do, and no moment is ever its own. So a
    /// moment of ANY view here is taken for it, and its own wait bounds
    /// that as ever. An app that HAS a view here is passed on by a moment
    /// of its own view and by no other. THE RECORD OF A NETWORK'S CARRIES
    /// IS NO APP'S, AND IS NOT ON THIS LIST ([`A_CARRYS_SIGN_IN_ON`]): the
    /// bridge's moment alone is one for it ([`Driver::moment`]).
    fn moment_for(&self, app: &str) -> Vec<String> {
        let mut waiting: BTreeSet<&str> = self
            .failed_subs
            .keys()
            .map(String::as_str)
            .chain(self.held.values().map(|(call, _)| call.app.as_str()))
            .collect();
        waiting.remove(app);
        waiting.retain(|other| !other.starts_with(A_CARRYS_SIGN_IN_ON));
        waiting.retain(|other| self.view_open(other).is_none());
        std::iter::once(app)
            .chain(waiting)
            .map(str::to_string)
            .collect()
    }

    /// A PERSON'S MOMENT IN `app`, as far as this host sees one:
    ///   - the app's view was opened or brought to the front at a terminal
    ///     ([`Driver::view_front`]), WHOEVER CAUSED THAT: the person; a
    ///     question a plugin presents in that app's view (`present`); the
    ///     way home when a view said it is done (`quit`: the home app's
    ///     view comes to the front);
    ///   - a key that a terminal passes to the app's view, or the pointer:
    ///     a press, its release, each notch of the wheel
    ///     ([`Driver::tell_view`]);
    ///   - a command of this run that stands in for the app's view and
    ///     calls its plugin (`psicl <app> <command>`, `psicl call`, a line
    ///     of `psicl session`, and `psicl send` to another network, which
    ///     calls the plugin of the app that carries it there:
    ///     `crate::reflect`).
    /// Every other call of a plugin's is none, whatever it asks, and so is
    /// every other one of a view's (a tick, an event of its plugin's). So
    /// a moment is not always a person's act: THE WAIT BOUNDS WHAT ANY OF
    /// THEM CAUSES. What waits for a moment,
    /// with no timer in its place: THE APP'S SUBSCRIPTIONS THAT ARE HELD
    /// since one of its came to nothing ([`Driver::pass_on`]): a moment of
    /// THAT app, not sooner than the wait, passes them on. A moment of
    /// another app's view does nothing for them; but see
    /// [`Driver::moment_for`], for an app that has no view here. AND THE
    /// EVENT SOCKET'S NEXT SIGN-IN, after one for it that could not be
    /// made ([`THE_SOCKETS_SIGN_IN`]): a moment of ANY app's, not sooner
    /// than that record's own wait. FIRST, so that a subscription this
    /// moment passes on goes the whole road. (Nothing is held under that
    /// name: the moment begins no sign-in and no connection. And the
    /// record is on [`Driver::moment_for`]'s list too, as what has no
    /// view here: passed on there once more, which changes nothing.)
    /// AND THE NEXT CARRY TO A NETWORK, after one whose sign-in there
    /// came to nothing ([`A_CARRYS_SIGN_IN_ON`]): a moment of THE
    /// BRIDGE'S, whose view is the one that asks for a carry, not sooner
    /// than that record's own wait. A moment of another app's does
    /// nothing for it. (Nothing is held under that name either: the
    /// moment begins no carry, and no sign-in.)
    pub fn moment(&mut self, app: &str) {
        self.pass_on(THE_SOCKETS_SIGN_IN);
        if app == crate::across::BRIDGE {
            let carries: Vec<String> = self
                .failed_subs
                .keys()
                .filter(|record| record.starts_with(A_CARRYS_SIGN_IN_ON))
                .cloned()
                .collect();
            for record in carries {
                self.pass_on(&record);
            }
        }
        for one in self.moment_for(app) {
            self.pass_on(&one);
        }
    }

    /// The name the record of the carries to `network` is kept under
    /// ([`A_CARRYS_SIGN_IN_ON`]): `network` is that network's address.
    fn carrys_record(network: &str) -> String {
        format!("{A_CARRYS_SIGN_IN_ON}{network})")
    }

    /// A CARRY TO `network` IS OVER, and `sign_in` says how the sign-ins
    /// stand that it made for the account's session there
    /// ([`renewal::LastSignIn`]). COUNTED ONCE FOR THE CARRY where that
    /// came to nothing, however many sign-ins its side began: from now a
    /// carry to that network waits ([`Driver::carry_waits`]), and the
    /// wait is from now, by this driver's clock ([`Driver::sub_failed`]).
    /// THE RECORD ENDS where the sign-in was made. A carry that made no
    /// sign-in there leaves the record as it is.
    pub(crate) fn carry_ended(&mut self, network: &str, sign_in: renewal::LastSignIn) {
        let record = Self::carrys_record(network);
        match sign_in {
            renewal::LastSignIn::CameToNothing => self.sub_failed(&record),
            renewal::LastSignIn::Made => {
                self.failed_subs.remove(&record);
            }
            renewal::LastSignIn::None => {}
        }
    }

    /// WHETHER A CARRY TO `network` WAITS NOW: one before it made a
    /// sign-in there that came to nothing ([`Driver::carry_ended`]), and
    /// no moment of the bridge's came since that was past the wait
    /// ([`Driver::moment`]). Nothing is opened for such a carry and
    /// neither network is asked anything: it is answered at once
    /// (`across.rs`: `asked`).
    pub(crate) fn carry_waits(&self, network: &str) -> bool {
        self.held_now(&Self::carrys_record(network), &Default::default())
    }

    /// Whether the terminal `seat` has `app`'s view.
    fn view_at(&self, seat: SeatId, app: &str) -> bool {
        match &self.views {
            Some(views) => views.has(seat, app),
            None => {
                seat == 0
                    && self
                        .broker
                        .has(&psibase_client_plugin::envelope::view_address(app))
            }
        }
    }

    /// THE VIEW OF `app` WAS OPENED OR CAME TO THE FRONT at the terminal
    /// `seat`: a person looks at it. A moment of that app's, where that
    /// terminal has the app's view.
    pub fn view_front(&mut self, seat: SeatId, app: &str) {
        if self.view_at(seat, app) {
            self.moment(app);
        }
    }

    /// Whether nothing of `app` is followed now because A SUBSCRIPTION OF
    /// ITS IS HELD, or was held, is passed on and is NOT ANSWERED YET (the
    /// browser host's `quiet`). Only a call somebody still waits for
    /// counts: one that was failed, let go of, or whose asker ended does
    /// not. Never for a guest: nothing of a service is followed for a
    /// guest at all, and its plugin was told so (`not-signed-in`).
    fn quiet(&self, app: &str) -> bool {
        let held = self
            .held
            .iter()
            .map(|(id, (call, _))| (id, call.app.as_str()));
        let passed_on = self.passed_on.iter().map(|(id, of)| (id, of.as_str()));
        !self.user.is_empty()
            && held
                .chain(passed_on)
                .any(|(id, of)| of == app && self.broker.is_open(*id))
    }

    /// A HELD SUBSCRIPTION IS SAID, NOT KEPT SILENT (the browser host's
    /// `saysHeld`). WHAT A TERMINAL'S BAR SAYS OF THE CONNECTION WHILE
    /// `app` IS IN FRONT THERE: the socket's word; and where that word is
    /// "live" and a subscription of the app's is held ([`Driver::quiet`]),
    /// that what the app shows is NOT LIVE, with [`HELD_REASON`]. From the
    /// hold until the subscription is passed on AND answered: until its
    /// answer nothing is followed yet. The plugin is told nothing new
    /// while its call is held, so its view goes on showing what it had,
    /// and a bar that says "live" above it says what is not so.
    ///
    /// Only the app in front is asked about: an app behind says nothing.
    /// While the socket's own word is not "live", that word is what is
    /// said. No view is told: the bar is the terminal's own.
    pub fn said_to(&self, app: &str) -> Connection {
        match self.connection {
            Connection::Live if self.quiet(app) => Connection::NotLive(HELD_REASON.to_string()),
            _ => self.connection.clone(),
        }
    }

    /// WHETHER THE EVENT SOCKET STANDS OR IS BEING MADE: what was asked of
    /// it and has no answer yet is then on its way.
    ///   - It lives; or a connection is being made (it has said no word
    ///     yet, or "connecting": its first connection, the one after a
    ///     switch of forks, or the one this driver's word will have made
    ///     when the sign-in that is being made has given a token).
    ///   - A connection ended and the socket pauses before the next, on
    ///     its own clock: NO. When the pause is over the socket says so
    ///     (`events::Event::Connects`): from then on, yes.
    ///   - It rests, closed for the sign-in: only while a sign-in is being
    ///     made, of which this driver's word to it comes
    ///     ([`Driver::signs_in_for_the_socket`]).
    fn the_socket_comes(&self) -> bool {
        match &self.connection {
            Connection::Live | Connection::Connecting => true,
            Connection::Quiet => self.socket.is_some(),
            Connection::Reconnecting(_) | Connection::NotLive(_) => {
                self.connects || self.signs_in_for_the_socket()
            }
        }
    }

    /// WHETHER THE CALL TO THE HOST `id`, made as `method` and still open,
    /// IS ONE THAT SOMEBODY OTHER THAN ITS PLUGIN'S OWN CLOCK OWES AN ANSWER
    /// TO: the node (a read, a door, a push, a file), the vault or a
    /// person's answer to a question, another service of the host's.
    ///
    /// NOT OWED:
    ///   - the plugin's own clocks: `sleep` and `wake_at`;
    ///   - a subscription that is HELD: it was never sent;
    ///   - a subscription that was ANSWERED, the chain's head among them:
    ///     it stands and may be updated, and nothing says when;
    ///   - a subscription with no answer yet whose socket neither stands
    ///     nor is being made ([`Driver::the_socket_comes`]).
    ///
    /// OWED ITS FIRST ANSWER: a subscription that was given the socket and
    /// has had no answer, while that socket stands or is being made (one
    /// asked again for a too early block among them: the host itself asks
    /// again); and one that is not on the list yet (its door is asked, or
    /// a sign-in is made for it): a request is on its way.
    fn owed(&self, id: u64, method: &str) -> bool {
        match method {
            "sleep" | "wake_at" => false,
            "subscribe" => {
                if self.held.contains_key(&id) {
                    return false;
                }
                match self.subs.values().find(|sub| sub.call == id) {
                    Some(sub) => {
                        sub.command.is_some() && sub.at.is_none() && self.the_socket_comes()
                    }
                    None => true,
                }
            }
            _ => true,
        }
    }

    /// A COMMAND OF THIS RUN STANDS IN FOR A VIEW AND WAITS FOR ITS PLUGIN
    /// (`crate::reflect`): its request is `root`, and its answer is not
    /// there. WHETHER IT ENDS HERE, and in what words.
    ///
    /// IT ENDS where a subscription is held THAT IS THE COMMAND'S OWN and
    /// whose plugin still waits for it, AND NOTHING IS OWED: no call to
    /// the host is open that somebody other than a plugin's own clock owes
    /// an answer to ([`Driver::owed`]), and no request waits in the broker
    /// for a plugin or for a person's decision. Then nothing that is on
    /// its way brings the command its answer: only a later moment passes
    /// the held on, and the next command is that moment. So it does not
    /// wait for its request's time: it is told at once that the app is
    /// not live, and why: a failure of the kind [`kind::NOT_LIVE`], in
    /// the words [`AT_THE_HOLD`].
    ///
    /// ITS OWN is a held subscription
    ///   - that was made for the command's request: the call's root is
    ///     that request ([`HostCall::root`]), whichever app's plugin made
    ///     it; or
    ///   - of the app the command was sent to, made for that request or
    ///     of the plugin's own accord: the command's answer may wait for
    ///     it either way.
    /// ANOTHER APP'S HELD SUBSCRIPTION THAT WAS NOT MADE FOR THIS REQUEST
    /// NEITHER ENDS THE COMMAND NOR IS NAMED IN ITS WORDS: the command
    /// asked nothing of that app, and waits as it does where nothing is
    /// held.
    ///
    /// WHILE SOMETHING IS OWED THE COMMAND WAITS, as before: a transaction
    /// that was pushed is never cut off, nor a read, a question, or a
    /// subscription's first answer. The look is made again after each
    /// step of the driver: every answer, refusal and end is one.
    ///
    /// THE LOOK IS FOR A DRIVER WHOSE LAST BURST LEFT NO WORK
    /// ([`Driver::settle`]), and its caller makes it only then
    /// (`crate::reflect`). What a burst left at its most is on its way
    /// too, and is in none of the lists read here: a plugin that asks the
    /// host one thing after another, each answered at once, has no call
    /// open between two bursts.
    ///
    /// WHAT IS KNOWN OF THE TRANSACTIONS THAT WERE SENT WHILE THE COMMAND
    /// RAN is said after that ([`Driver::known`]): that one of its own was
    /// applied, that one a plugin sent of its own accord was, that an
    /// outcome is not known. Whoever reads the words does not send again
    /// what was applied.
    ///
    /// NO CLOCK: the look is at what the driver and the broker hold.
    pub fn not_live(&mut self, root: u64) -> Option<String> {
        // (The app the command was sent to.)
        let command = self.command.as_ref().filter(|command| command.root == root);
        let sent_to = command.map(|command| &command.app);
        let mut apps: Vec<&str> = Vec::new();
        for (id, (call, _)) in &self.held {
            let its_own = call.root == root || Some(&call.app) == sent_to;
            if its_own && self.broker.is_open(*id) && !apps.contains(&call.app.as_str()) {
                apps.push(&call.app);
            }
        }
        if apps.is_empty() || self.broker.waits_beside_the_host() {
            return None;
        }
        let owed = self
            .broker
            .open_host_calls()
            .iter()
            .any(|(id, method)| self.owed(*id, method));
        if owed {
            return None;
        }
        // WHY, AND WHO ASKS AGAIN. A guest's is not asked again by anybody:
        // signing in comes first.
        let named = apps.join(", ");
        let said = if self.a_guest() {
            NOBODY_IS_SIGNED_IN.replace("{apps}", &named)
        } else {
            let wait = apps.iter().map(|app| self.wait_of(app)).max().unwrap_or(0);
            let mut said = AT_THE_HOLD.replace("{apps}", &named);
            said.push_str(&self.who_asks_again(wait));
            said
        };
        let mut words = failure(kind::NOT_LIVE, said);
        words.push_str(&self.known().said_at_the_hold());
        // (It ends here: no command waits any more.)
        self.command_over(root);
        Some(words)
    }

    /// A COMMAND OF THIS RUN STANDS IN FOR A VIEW AND HAS ASKED THE PLUGIN
    /// OF `app`, as the request `root` (what `Broker::request_as` gave):
    /// it waits from now. (Whatever was kept for a request before it is
    /// gone: that one's call ended, or was let go of.)
    pub fn command_begins(&mut self, root: u64, app: &str) {
        self.command = Some(Waits {
            root,
            app: app.to_string(),
        });
    }

    /// WHETHER A TRANSACTION COUNTS FOR THE COMMAND OF THIS RUN, and whose
    /// it is: THE ONE PLACE THAT SAYS SO, where a plugin asks for its
    /// sending (`call`).
    ///   - the command's request is at the root of the call
    ///     ([`HostCall::root`]): the command's own, whichever app's plugin
    ///     sends it;
    ///   - no view's request is (root 0): the plugin sends it OF ITS OWN
    ///     ACCORD;
    ///   - ANOTHER VIEW'S REQUEST IS: none of this command's. It is not
    ///     counted, and nothing is said of it here.
    fn counts_for_the_command(&self, call: &HostCall) -> Option<Whose> {
        let its_request = |command: &Waits| command.root == call.root;
        match (self.command.as_ref().is_some_and(its_request), call.root) {
            (true, _) => Some(Whose::TheCommands),
            (false, 0) => Some(Whose::OwnAccord(call.app.clone())),
            (false, _) => None,
        }
    }

    /// A NEW COMMAND OF THIS RUN BEGINS (a `call` line of a session): what
    /// was sent while the one before it ran is that one's, and the record
    /// begins anew ([`SentMeanwhile`]). A one-shot run never calls this:
    /// it has one command. So this is also how the driver knows that the
    /// run is a session, where another command may follow this one
    /// ([`Driver::who_asks_again`]).
    pub fn new_command(&mut self) {
        self.sent_meanwhile = SentMeanwhile::default();
        self.in_a_session = true;
    }

    /// WHO ASKS AGAIN for the apps a command ended at the hold for, as
    /// that command is told ([`AT_THE_HOLD`]). `wait`: the longest of what
    /// is left of those apps' waits now, in milliseconds
    /// ([`Driver::wait_of`]): a command that comes when that is over is a
    /// moment that passes every one of them on.
    ///   - A RUN OF ONE COMMAND ends here, and the record of what came to
    ///     nothing is this process's: a new run has none and asks at once.
    ///     No wait is named, for none is kept.
    ///   - IN A SESSION the wait is named as it is now, in whole seconds
    ///     rounded up: a command at that time or later asks again. Where
    ///     nothing is left of it, the next command does.
    fn who_asks_again(&self, wait: u64) -> String {
        match (self.in_a_session, wait.div_ceil(1000)) {
            (false, _) => A_NEW_RUN_ASKS.to_string(),
            (true, 0) => THE_NEXT_COMMAND_ASKS.to_string(),
            (true, seconds) => A_LATER_COMMAND_ASKS.replace("{wait}", &seconds_said(seconds)),
        }
    }

    /// WHETHER THIS CLIENT IS A GUEST TO THE NODE: nobody is signed in, and
    /// the node gave it a token all the same. A service's subscription of
    /// such a client is failed here as not signed in, each time
    /// ([`Driver::plugin_call`]: `subscribe`).
    fn a_guest(&self) -> bool {
        self.user.is_empty() && self.node.token.is_some()
    }

    /// WHAT IS KNOWN NOW OF THE TRANSACTIONS THAT WERE SENT WHILE THE
    /// COMMAND OF THIS RUN RAN ([`Known`]): the one value a failed run's
    /// exit status, what the run says and writes down of an applied
    /// transaction, a session's members and the words of an end at the
    /// hold are made of.
    pub fn known(&self) -> Known {
        self.sent_meanwhile.known()
    }

    /// The command whose request was `root` has its answer: nothing is
    /// kept for it.
    pub fn command_over(&mut self, root: u64) {
        let its = |command: &Waits| command.root == root;
        if self.command.as_ref().is_some_and(its) {
            self.command = None;
        }
    }

    /// A subscription's query is given the event socket: it was not held,
    /// or a moment passed it on. Where the socket is closed for the
    /// sign-in, that is what moves it ([`Driver::asked_while_closed`]).
    fn asks_the_socket(&mut self, command: events::Command) -> Result<()> {
        self.events_socket()
            .send(command)
            .map_err(|_| anyhow!("the event socket is gone"))?;
        self.asked_while_closed();
        Ok(())
    }

    fn events_socket(&mut self) -> &mpsc::UnboundedSender<events::Command> {
        if self.socket.is_none() {
            let (commands, receiver) = mpsc::unbounded_channel();
            let (events_tx, mut events_rx) = mpsc::unbounded_channel();
            let clock = events::the_runtimes_clock();
            tokio::spawn(events::run(self.node.clone(), receiver, events_tx, clock));
            let tx = self.tx.clone();
            tokio::spawn(async move {
                while let Some(event) = events_rx.recv().await {
                    if tx.send(Msg::Socket(event)).is_err() {
                        break;
                    }
                }
            });
            self.socket = Some(commands);
        }
        self.socket.as_ref().unwrap()
    }

    /// A plugin's persistent tables: a file per user and service on this
    /// device. Read again at every use: it is small, and another psicl of
    /// the same user may have written it (the design's answer is one
    /// broker per user that others attach to; until then the file is the
    /// one copy, replaced whole and atomically, written under a lock).
    fn tables_of(&mut self, service: &str) -> &mut Tables {
        let path = self.home.tables(&self.chain, &self.user, service);
        let store = std::fs::read(&path)
            .ok()
            .and_then(|bytes| psio::from_pssz::<Store>(&bytes).ok())
            .unwrap_or_default();
        self.tables
            .insert(service.to_string(), Tables { store, path });
        self.tables.get_mut(service).unwrap()
    }

    /// Has the request made, for a host that is on the list; the answer goes to the plugin when it comes.
    fn outside_request(&mut self, id: u64, host: String, request: host::OutsideRequest) {
        let Some(client) = self.outside.clone() else {
            return self.broker.host_fail(
                id,
                &failure(kind::HOST, "this client can make no outside request"),
            );
        };
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = client
                .fetch(&host, request)
                .await
                .map(|answer| psio::to_pssz(&answer));
            let _ = tx.send(Msg::Done { id, result });
        });
    }

    // -----------------------------------------------------------------
    // Questions

    /// Whether a question is open on any terminal.
    fn questions_open(&self) -> bool {
        self.terminals
            .values()
            .any(|terminal| !terminal.questions.is_empty())
    }

    /// Asks the person at `seat`. Nobody's, or a terminal that has left:
    /// the question is refused as the host's own ([`no_terminal`]; nobody
    /// said no), and no other terminal is asked in its place. ONE MORE
    /// THAN ITS APP MAY HAVE WAITING THERE ([`MOST_ASKED`]) is not asked
    /// either ([`Driver::not_asked`]).
    pub(crate) fn ask(&mut self, seat: Option<SeatId>, question: Question) {
        let open = self.questions_open();
        let Some(terminal) = seat.and_then(|seat| self.terminals.get_mut(&seat)) else {
            return self.decide(seat, question, Answer::Gone);
        };
        let waiting = terminal.questions.iter();
        let waiting = waiting.filter(|waits| waits.asker() == question.asker());
        if waiting.count() >= MOST_ASKED {
            return self.not_asked(question);
        }
        terminal.questions.push_back(question);
        if !open {
            self.question_since = Some(self.now());
        }
    }

    /// ONE QUESTION MORE THAN ITS APP MAY HAVE WAITING AT THE TERMINAL
    /// ([`MOST_ASKED`]): it is not asked, and what waited for its answer
    /// is refused as THE HOST'S OWN (the kind `host`). Not as nobody's
    /// ([`no_terminal`]): a terminal is there. And never as the person's
    /// no (`declined`): nobody was asked. ONE SENTENCE for every kind of
    /// question ([`not_asked_words`]), which names the app as the
    /// terminal names it to a person; after it the question's title,
    /// where the plugin's call is told by one (an `ask`, an `outside`).
    /// A TRANSACTION WHOSE QUESTION IT WAS (whether to sign it, or the
    /// passphrase of its key) is forgotten whole: nothing is signed, and
    /// nothing is sent. A carry's thread takes a yes or a no and no
    /// words: it is told that nobody said yes.
    fn not_asked(&mut self, question: Question) {
        let sentence = not_asked_words(question.asker());
        let titled = failure(kind::HOST, format!("{sentence}: {}", question.title));
        let plain = failure(kind::HOST, &sentence);
        match question.kind {
            QuestionKind::Ask { call, .. } | QuestionKind::Outside { call, .. } => {
                self.broker.host_fail(call, &titled)
            }
            QuestionKind::Sign { call } | QuestionKind::Passphrase { call } => {
                self.waiting.remove(&call);
                self.broker.host_fail(call, &plain);
            }
            QuestionKind::Pick { call, .. } | QuestionKind::Save { call, .. } => {
                self.broker.host_fail(call, &plain)
            }
            QuestionKind::Background { waiting, .. } => {
                for (call, _, _) in waiting {
                    self.broker.host_fail(call, &plain);
                }
            }
            QuestionKind::Across { id } => crate::across::answered(self, id, false),
        }
    }

    /// The question that is open on `seat`, if one is: that terminal's
    /// input goes to it and nowhere else.
    pub fn question(&self, seat: SeatId) -> Option<&Question> {
        self.terminals
            .get(&seat)
            .and_then(|terminal| terminal.questions.front())
    }

    /// The person at `seat` answers the question open THERE.
    pub fn answer(&mut self, seat: SeatId, answer: Answer) {
        let Some(question) = self
            .terminals
            .get_mut(&seat)
            .and_then(|terminal| terminal.questions.pop_front())
        else {
            return;
        };
        self.question_taken_down();
        self.decide(Some(seat), question, answer);
        self.settle();
    }

    /// A question was taken down. If none is open any more, the time one
    /// was open is counted for the waits it paused ([`Driver::tick`]).
    fn question_taken_down(&mut self) {
        if !self.questions_open() {
            if let Some(since) = self.question_since.take() {
                self.paused_ms += self.now().saturating_sub(since);
            }
        }
    }

    fn decide(&mut self, seat: Option<SeatId>, question: Question, answer: Answer) {
        match (question.kind, answer) {
            (QuestionKind::Across { id }, answer) => {
                crate::across::answered(self, id, matches!(answer, Answer::Choice(0)))
            }
            // The terminal left with the question open: nobody answered,
            // and nothing is kept.
            (QuestionKind::Background { waiting, .. }, Answer::Gone) => {
                for (call, _, _) in waiting {
                    self.broker.host_fail(call, &failure(kind::HOST, ASK_ENDED));
                }
            }
            // ALLOW is kept as on and answered true; NOT NOW is kept as off
            // and answered false, and from then on only `psicl background`
            // turns it on. Closed with neither: NOTHING IS KEPT, the answer
            // is no, and the app may ask again.
            (
                QuestionKind::Background {
                    app,
                    reason,
                    waiting,
                },
                answer,
            ) => {
                let said = match answer {
                    Answer::Choice(0) => Some(true),
                    Answer::Choice(1) => Some(false),
                    _ => None,
                };
                let kept =
                    match said {
                        Some(on) => {
                            crate::background::Switches::of(&self.home, &self.chain, &self.user)
                                .set(&app, on, Some(&reason), self.now())
                        }
                        None => Ok(()),
                    };
                for (call, _, _) in waiting {
                    match &kept {
                        Ok(()) => self.broker.host_reply(
                            call,
                            OK,
                            psio::to_pssz(&(said == Some(true))),
                        ),
                        Err(error) => self.broker.host_fail(
                            call,
                            &failure(
                                kind::HOST,
                                format!("background_ask: the answer could not be kept on this device: {error:#}"),
                            ),
                        ),
                    }
                }
            }
            // Yes: on the list from now on, and the request is made.
            (
                QuestionKind::Outside {
                    call,
                    app,
                    via,
                    host,
                    request,
                },
                Answer::Choice(0),
            ) => {
                match crate::outside::List::of(&self.home, &self.chain, &self.user).set(
                    &app,
                    &via,
                    &host,
                    true,
                    self.now(),
                ) {
                    Ok(()) => self.outside_request(call, host, request),
                    Err(error) => self.broker.host_fail(
                        call,
                        &failure(
                            kind::HOST,
                            format!("your list of outside hosts could not be written: {error:#}"),
                        ),
                    ),
                }
            }
            (
                QuestionKind::Outside {
                    call,
                    app,
                    via,
                    host,
                    ..
                },
                Answer::Gone,
            ) => self.broker.host_fail(
                call,
                &no_terminal(format!(
                    "nobody is here to be asked: {}",
                    crate::outside::allowance_text(&app, &via, &host, "may not contact")
                )),
            ),
            // Anything else is no: nothing is remembered, and it is asked again the next time.
            (
                QuestionKind::Outside {
                    call,
                    app,
                    via,
                    host,
                    ..
                },
                _,
            ) => self
                .broker
                .host_fail(call, &crate::outside::not_allowed(&app, &via, &host)),
            // Nobody was there to answer: the host's own refusal, and
            // nothing is kept of what was asked about.
            (QuestionKind::Ask { call, .. }, Answer::Gone) => self.broker.host_fail(
                call,
                &no_terminal(format!("nobody is here to be asked: {}", question.title)),
            ),
            (QuestionKind::Sign { call }, Answer::Gone) => {
                self.waiting.remove(&call);
                self.broker.host_fail(call, &no_terminal("a transaction that crosses apps needs your approval, and nobody is here to be asked"));
            }
            (QuestionKind::Passphrase { call }, Answer::Gone) => {
                self.waiting.remove(&call);
                self.broker.host_fail(
                    call,
                    &no_terminal(
                        "the key is locked, and nobody is here to be asked its passphrase",
                    ),
                );
            }
            (QuestionKind::Pick { call, .. } | QuestionKind::Save { call, .. }, Answer::Gone) => {
                self.broker
                    .host_fail(call, &no_terminal("nobody is here to choose a file"))
            }
            // What the user chose in the chooser: handles to it, for the
            // app that asked and no other.
            (QuestionKind::Pick { call, options }, Answer::Files(paths, hidden)) => {
                match self.grants.grant(
                    &question.app,
                    &paths,
                    options.files,
                    options.folders,
                    hidden,
                ) {
                    Ok(picked) => self.broker.host_reply(call, OK, psio::to_pssz(&picked)),
                    Err(error) => self.broker.host_fail(call, &format!("{error:#}")),
                }
            }
            // Nothing was chosen: an ordinary answer.
            (QuestionKind::Pick { call, .. }, _) => {
                self.broker
                    .host_reply(call, OK, psio::to_pssz(&Vec::<host::Picked>::new()))
            }
            (QuestionKind::Save { call, .. }, Answer::Files(paths, _)) => match paths
                .first()
                .ok_or_else(|| anyhow!("no place was chosen"))
                .and_then(|path| self.grants.grant_save(&question.app, path))
            {
                Ok(kept) => self.broker.host_reply(call, OK, psio::to_pssz(&Some(kept))),
                Err(error) => self.broker.host_fail(call, &format!("{error:#}")),
            },
            (QuestionKind::Save { call, .. }, _) => {
                self.broker
                    .host_reply(call, OK, psio::to_pssz(&None::<host::Picked>))
            }
            (QuestionKind::Ask { call, .. }, Answer::Choice(index)) => {
                self.broker
                    .host_reply(call, OK, psio::to_pssz(&(index as u32)));
            }
            (QuestionKind::Ask { call, .. }, _) => self.broker.host_fail(
                call,
                &failure(kind::DECLINED, "the question was not answered"),
            ),
            (QuestionKind::Sign { call }, Answer::Choice(0)) => self.approved(call),
            (QuestionKind::Sign { call }, _) => {
                self.waiting.remove(&call);
                self.broker.host_fail(
                    call,
                    &failure(kind::DECLINED, "you did not approve the transaction"),
                );
            }
            (QuestionKind::Passphrase { call }, Answer::Text(passphrase)) => {
                let key = self.key.clone().unwrap_or_default();
                match self.vault.unlock(&key, &passphrase) {
                    Ok(()) => self.approved(call),
                    Err(error) => {
                        // Asked again, saying why.
                        self.ask(
                            seat,
                            Question {
                                app: question.app,
                                title: question.title,
                                lines: vec![format!("{error:#}. Try again, or Esc to give up.")],
                                kind: QuestionKind::Passphrase { call },
                            },
                        );
                    }
                }
            }
            (QuestionKind::Passphrase { call }, _) => {
                self.waiting.remove(&call);
                self.broker
                    .host_fail(call, &failure(kind::DECLINED, "the key stayed locked"));
            }
        }
    }

    // -----------------------------------------------------------------
    // Transactions
    //
    // PROTOTYPE: psicl assembles, signs and pushes the transaction itself
    // (with the psibase library). In the design this is the work of the
    // `transact` client plugin and of `auth-sig`'s, which are not moved yet.

    /// `said`: THE BROKER'S RECORD OF THE TRANSACTION (the call's body,
    /// [`submit_said`]). WHAT IS DECIDED HERE IS DECIDED BY IT: whether the
    /// person is asked (`confirm`), under whose permission and with whose
    /// word it is not (`under`, `joined`), what leads for fuel (`fuel`),
    /// the words of one sent in the background (`permission`), and the
    /// transaction itself. Every account in it is a NUMBER and is compared
    /// as one; an action's service and method are moved into what is
    /// signed as the two numbers they are, and no name is turned.
    ///   - `said.submit.evidence_by`: for each piece of evidence, the app
    ///     whose plugin attached it;
    ///   - `said.submit.own`: the positions in the actions of those the
    ///     submitting plugin itself added, kept with the transaction and
    ///     not read here.
    /// `call`: which call it answers (`id`), and the NAMES of the app and
    /// of where it started, for a person's eyes and for what this host
    /// keeps by an app's name (its open views, the background switch, the
    /// question, the waiting transaction's app). THE TWO NAMES ARE HELD TO
    /// THE RECORD'S NUMBERS FIRST: a call that names another app than its
    /// record does is no transaction, and nothing is signed for it. (And
    /// the address of the module that asked, for one sent in the
    /// background: [`Driver::in_background`].)
    fn submit(&mut self, call: HostCall, said: SubmitCall) -> Result<()> {
        // THE NAMES BESIDE THE RECORD ARE THE RECORD'S NUMBERS, before
        // anything else is read: what is decided below by an app's NAME is
        // then decided for the app the record holds, and for no other. (An
        // app whose number is a hash: its name gives that number here as it
        // did where the broker kept it.) Refused in the words the browser's
        // host says it in.
        if account_said(&call.app) != Some(said.app)
            || account_said(&call.origin) != Some(said.origin)
        {
            return Err(anyhow!(
                "{}: the call names another app than its record does",
                call.method
            ));
        }
        // WHICH VIEW ASKED, before anything more: a transaction that no
        // view's open request accounts for (one a plugin starts from an
        // event or a timer) is refused here, whatever it is sent with.
        // Nothing of it is packed, approved or kept. ONE WAY THROUGH for
        // one with no view's request at its root at all (`root` 0): the
        // app's own, SENT IN THE BACKGROUND by the rule every host keeps
        // ([`Driver::in_background`]), for a terminal that has the app's
        // view open. What that rule refuses is refused in the same words
        // as ever, and then which condition failed.
        // (THE WORDS of one sent in the background: what its plugin gave
        // `submit_under`, by the record's `permission`. They go with it to
        // where it is sent, and are what the person is told then.)
        let background: Option<String> =
            (said.root == 0).then(|| said.permission.clone().unwrap_or_default());
        let seat = match &background {
            Some(_) => self
                .in_background(&call, &said)
                .map_err(|why| anyhow!("{}", crate::background::not_in_background(&why)))?,
            None => self
                .view_that_asked(said.root, said.origin)
                .map_err(|why| anyhow!("{}", failure(kind::HOST, why)))?,
        };
        let Submit {
            actions,
            evidence,
            evidence_by,
            own,
        } = said.submit;
        let (evidence, by) = (
            evidence.unwrap_or_default(),
            evidence_by.unwrap_or_default(),
        );
        // The broker checked the evidence; the host checks once more what
        // it is about to sign: the bounds, never a key verifier, and never
        // on a transaction the user would have to be asked about.
        if !evidence.is_empty() {
            if let Some(why) = psibase_client_plugin::host::evidence_out_of_bounds(&evidence) {
                return Err(anyhow!("{why}"));
            }
            if let Some(piece) = evidence
                .iter()
                .find(|piece| key_verifier(piece.verify_service))
            {
                return Err(anyhow!(
                    "{} checks the signatures of accounts: no evidence names it",
                    piece.verify_service
                ));
            }
            if said.confirm {
                return Err(anyhow!("a transaction with evidence is one app's own"));
            }
            // Every piece is somebody's: the broker checked its verify
            // service against THAT app's list. One without is not signed.
            if by.len() != evidence.len() {
                return Err(anyhow!(
                    "a transaction's evidence says who attached each piece"
                ));
            }
            let said = format!(
                "{} carries evidence: {}",
                call.app,
                evidence
                    .iter()
                    .zip(&by)
                    .map(|(piece, by)| {
                        let whose = if *by == said.app {
                            String::new()
                        } else {
                            format!(", attached by {by}")
                        };
                        format!(
                            "a proof of {} bytes for {}{whose}",
                            piece.proof.len(),
                            piece.verify_service
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            crate::dev_log(&said);
            if self.unattended_of(Some(seat)).is_some() && !self.term(seat).quiet {
                eprintln!("psicl: {said}");
            }
        }
        // THE GUARDED SERVICES AND THE FRONTS, by the one rule every host
        // keeps (`psibase_broker::broker::guarded_refusal`; the browser's is
        // consent.ts): by whose page started it, whose plugin submitted,
        // under whose permission and who joined. A transaction the person
        // would be asked about that holds an account-control service's
        // action is not handed here: the broker refuses it where it leaves
        // (`Broker::hand_to_driver`).
        if let Some(why) =
            psibase_broker::broker::guarded_refusal(said.origin, said.app, said.under, &said.joined)
        {
            return Err(anyhow!("{why}"));
        }
        let sender = AccountNumber::from_exact(&self.user)
            .map_err(|_| anyhow!("not an account: {}", self.user))?;
        let packed = actions_to_sign(sender, actions);
        let id = call.id;
        crate::dev_log(&format!(
            "transaction for {} (origin {}{}): {}",
            call.app,
            call.origin,
            if said.confirm {
                ", the user is asked".to_string()
            } else if !said.joined.is_empty() {
                // (gofractally/psibase#2463: each of these apps' own plugins said the user allowed its actions.)
                format!(
                    ", allowed by {}",
                    said.joined
                        .iter()
                        .map(|j| format!("{} ({})", j.service, how_said(j.how)))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                String::new()
            },
            packed
                .iter()
                .map(|a| format!("{}.{}", a.service, a.method))
                .collect::<Vec<_>>()
                .join(" + ")
        ));
        // Whose transaction it is: the terminal whose view's request led
        // to it. Its `--yes`, its passphrase, its question; nobody else's.
        // (One sent in the background: a terminal that has the app's view
        // open; nothing is asked there.)
        let seat = Some(seat);
        self.waiting.insert(
            id,
            (
                seat,
                call.app.clone(),
                packed.clone(),
                evidence,
                background,
                own,
            ),
        );
        // The signed-in user's own view asked its own app's plugin to act
        // on its own service: nothing is asked (the vault is unlocked once
        // per run). What crosses apps is asked.
        if !said.confirm {
            self.approved(id);
            return Ok(());
        }
        match &self.unattended_of(seat) {
            Some(unattended) if unattended.approve => self.approved(id),
            // (A terminal that leaves from here on, with the question open
            // or before it is put: `decide`, `Answer::Gone`.)
            Some(_) => {
                self.waiting.remove(&id);
                return Err(anyhow!(
                    "declined: a transaction that crosses apps needs your approval: run with --yes to give it"
                ));
            }
            None => {
                // What is signed is shown as the services' own schemas
                // read it: each action's arguments by name. The schemas
                // are the node's to give; an action it cannot describe is
                // shown as what it is, bytes.
                let mut lines = vec![match call.origin == call.app {
                    true => format!("{} asks to send, as {}:", call.app, self.user),
                    false => format!(
                        "{}, for the app {}, asks to send, as {}:",
                        call.app, call.origin, self.user
                    ),
                }];
                let (node, tx, app) = (self.node.clone(), self.tx.clone(), call.app.clone());
                tokio::spawn(async move {
                    lines.extend(describe_actions(&node, &packed).await);
                    let _ = tx.send(Msg::Described { id, app, lines });
                });
            }
        }
        Ok(())
    }

    /// The user said yes: the key (and its passphrase, where it is asked
    /// for), THEN the head, asked of the node, then the push.
    fn approved(&mut self, id: u64) {
        let Some((seat, app, _, _, background, _)) = self.waiting.get(&id) else {
            return;
        };
        let (seat, app, background) = (*seat, app.clone(), background.is_some());
        let Some(key) = self.key.clone() else {
            self.waiting.remove(&id);
            return self.broker.host_fail(
                id,
                &failure(
                    kind::HOST,
                    "no key for this account: `psicl key import`, then `psicl login`",
                ),
            );
        };
        // Locked: the passphrase THIS terminal's person gave beforehand
        // opens it; else the one psicl keeps for this key, as THIS
        // terminal has it (its own store, or what it lent), tried
        // silently; only where there is none, or it does not open the
        // key, is the person at this terminal asked. One terminal's
        // passphrase, given or lent, never unlocks the key for another's
        // transaction, nor for nobody's.
        let own = seat.and_then(|seat| self.terminals.get(&seat));
        let given = own.and_then(|terminal| terminal.passphrase.clone());
        let kept = own
            .map(|terminal| terminal.kept.of(&key))
            .unwrap_or_default();
        if !self.vault.is_unlocked(&key)
            && !(given.is_none() && crate::keep::unlock_with(&self.vault, &key, &kept))
        {
            if let Some(passphrase) = given {
                if let Err(error) = self.vault.unlock(&key, &passphrase) {
                    self.waiting.remove(&id);
                    return self.broker.host_fail(id, &format!("{error:#}"));
                }
            } else if background {
                // SENT IN THE BACKGROUND: nobody is asked anything for it,
                // the passphrase of its key included.
                self.waiting.remove(&id);
                return self.broker.host_fail(
                    id,
                    &crate::background::not_in_background(
                        "the key is locked: its passphrase is not asked for in the background",
                    ),
                );
            } else if seat.is_none() {
                self.waiting.remove(&id);
                return self.broker.host_fail(
                    id,
                    &no_terminal(
                        "the key is locked, and nobody is here to be asked its passphrase",
                    ),
                );
            } else if self.unattended_of(seat).is_some() {
                self.waiting.remove(&id);
                return self.broker.host_fail(
                    id,
                    &failure(kind::HOST, "the key is locked: set PSICL_PASSPHRASE"),
                );
            } else {
                return self.ask(
                    seat,
                    Question {
                        app,
                        title: "Passphrase of your key".to_string(),
                        lines: vec![format!(
                            "The key `{key}` in psicl's vault signs this transaction."
                        )],
                        kind: QuestionKind::Passphrase { call: id },
                    },
                );
            }
        }
        self.ask_head(id);
    }

    /// Asks the node for the head the waiting transaction `id` is signed
    /// against (`doc/consensus/claims.md`, section 8): ONE request for one
    /// signing, made only here, when the person has said yes and the key
    /// is open, so that nothing a person waits on comes between the head
    /// and the signature. The answer comes as [`Msg::SigningHead`], and
    /// the transaction is built, signed and pushed then ([`Driver::push`]).
    ///
    /// The event socket's block is not used for it: that is for following
    /// the chain, and says neither which block is final nor the pair a
    /// budget is counted in.
    ///
    /// WITH THE HEAD, and after it, the node is asked for what the key's
    /// claim takes its checker from ([`crate::node::Node::for_claim`]): the
    /// keys the signed-in account's record holds, and the network's key
    /// checkers with the code each holds now. The claim names the checker
    /// the record holds beside the key; for a key no record holds, the
    /// code its type's checker account holds
    /// ([`crate::vaultd::VaultClient::prepare`]). Asked for every signing
    /// and kept for none: between two transactions an account may store
    /// its key again, with another checker, and a checker account's code
    /// may be replaced. Where the head or the account's keys are not
    /// given, the transaction is refused with why and nothing is signed.
    ///
    /// AND, LAST, FOR A TRANSACTION THAT CARRIES EVIDENCE: the code that
    /// the accounts its evidence names hold now
    /// ([`crate::node::Node::evidence_code`]), one request for all of
    /// them. A piece of evidence names an account; its claim names that
    /// account's CODE, by the hash read here ([`Driver::push`]). Asked for
    /// every signing and kept for none, as the rest is. A transaction with
    /// no evidence asks nothing of it.
    fn ask_head(&mut self, id: u64) {
        self.heads_asked += 1;
        let (node, tx, user) = (self.node.clone(), self.tx.clone(), self.user.clone());
        // (The accounts the waiting transaction's evidence names, by
        // their numbers.)
        let named: Vec<AccountNumber> = self
            .waiting
            .get(&id)
            .map(|(_, _, _, evidence, _, _)| {
                evidence.iter().map(|piece| piece.verify_service).collect()
            })
            .unwrap_or_default();
        tokio::spawn(async move {
            let result: Result<_> = async {
                let head = node.signing_head().await?;
                let account = AccountNumber::from_exact(&user)
                    .map_err(|_| anyhow!("`{user}` is not an account"))?;
                let read = node.for_claim(account).await?;
                let named = crate::checker::EvidenceCode::accounts(named.into_iter())?;
                Ok((head, read, node.evidence_code(&named).await))
            }
            .await;
            let _ = tx.send(Msg::SigningHead { id, result });
        });
    }

    /// Signs the waiting transaction for the block `head` names and sends
    /// it: its header names that block and states its budget, and the key
    /// signs the hash of that block's whole id and the transaction's id
    /// ([`psibase::to_sign`]).
    ///
    /// IT IS SEQUENCED (gofractally/psibase#2512): it is signed after a
    /// person's confirmation, by a key that may ask for its passphrase,
    /// and this is reached only when all of that is done; still, it is a
    /// person's transaction, and every signer of a person's account uses
    /// the one mode. Its sequence is the HEAD BLOCK'S time in seconds, or
    /// one above the last this process signed for the first action's
    /// sender (`psibase::next_sequence`); it is good for 120 blocks after
    /// the block it names. This computer's clock is not read.
    ///
    /// `read`: the keys the signed-in account's record holds and the
    /// network's key checkers, as the node gave them with that head. The
    /// key's claim takes its checker out of them, and they are dropped
    /// here.
    ///
    /// `codes`: the code the accounts the transaction's evidence names hold
    /// now, as the node gave it with that head. EACH PIECE'S CLAIM NAMES
    /// THE CODE ITS ACCOUNT HOLDS, by its hash
    /// ([`crate::checker::ForClaim::evidence_checker`]): the plugin named
    /// an account, and the hash is written here and nowhere before. An
    /// account that holds no code the chain runs, one whose code could not
    /// be read, and one whose code is a key checker's: the plugin is told
    /// why, nothing is signed, nothing is pushed, and nothing is tried
    /// again.
    fn push(
        &mut self,
        id: u64,
        head: psibase::SigningHead,
        read: crate::checker::ForClaim,
        codes: crate::checker::EvidenceCode,
    ) {
        let Some((seat, app, actions, evidence, background, own)) = self.waiting.remove(&id) else {
            return;
        };
        // Whose answers the plugin is handed when the node has applied it:
        // of the actions it added itself, among those pushed here.
        let whose = OwnActions {
            actions: actions.len(),
            own,
        };
        // THE HOME'S SESSION IS LOOKED AT HERE, where the key is reached,
        // before anything is prepared or signed: another process may have
        // signed this home out, or in as somebody else, and this one not
        // know yet (a terminal with a broker of its own is told by nobody:
        // it looks at a key, and here). NOTHING IS SIGNED FOR A SESSION
        // THAT IS OVER, by the key of who was signed in; its terminals are
        // told what the home says now, at their next turn.
        if self.look_at_session() {
            let (what, _) = self.session_over.clone().unwrap_or_default();
            return self.broker.host_fail(id, &session_is_over(&what));
        }
        // SENT IN THE BACKGROUND: what let it through is looked at again
        // here, where the key is reached (the node was asked for the head
        // meanwhile): a view of the app is still open, and the switch,
        // read again, is still on.
        if background.is_some() {
            let why = if self.view_open(&app).is_none() {
                Some(format!("no view of {app} is open"))
            } else if !crate::background::Switches::of(&self.home, &self.chain, &self.user).on(&app)
            {
                Some(crate::background::switch_off(&app, &self.user))
            } else {
                None
            };
            if let Some(why) = why {
                return self
                    .broker
                    .host_fail(id, &crate::background::not_in_background(&why));
            }
        }
        // The account the sequence is of.
        let first = actions.first().map(|action| action.sender);
        let signed = (|| -> Result<(Vec<u8>, [u8; 32])> {
            let first = first.ok_or_else(|| anyhow!("a transaction with no action"))?;
            let transaction = Transaction {
                tapos: head.sequenced_tapos(first),
                actions,
                // Evidence: its claims, in the plugin's order. The key's
                // own claim is put before them (`prepare`), and the
                // signature before their proofs (`assemble_with`). Their
                // data are the plugin's bytes: nothing here reads them,
                // and which key signs does not depend on them. What checks
                // each is the code its account holds now, by its hash.
                claims: evidence
                    .iter()
                    .map(|piece| -> Result<psibase::Claim> {
                        // (The account is the piece's own number.)
                        Ok(read
                            .evidence_checker(piece.verify_service, &codes)?
                            .claim(piece.claim.clone()))
                    })
                    .collect::<Result<Vec<_>>>()?,
            };
            let key = self.key.clone().unwrap_or_default();
            // The transaction with the key's claim, naming the head's
            // block and stating its budget; its id; and what the key
            // signs, which is not the id.
            let signing = self
                .vault
                .prepare(&key, transaction, &SignFor::block(&head), &read)?;
            // What reaches the vault is the broker's decision: 32 bytes,
            // for a transaction it handed out, once. psicl only carries
            // them to the vault's process and the signature back.
            let call = self
                .broker
                .sign(id, signing.signed_hash.to_vec())
                .map_err(|why| anyhow!("{}", failure(kind::HOST, why)))?;
            let signature = self.vault.sign_digest(&key, &call.digest)?;
            // (Its id, the 32 bytes: what the plugin's receipt holds.)
            let txid: [u8; 32] = signing.id.into();
            Ok((
                VaultClient::assemble_with(
                    signing.packed,
                    signature,
                    evidence.into_iter().map(|piece| piece.proof).collect(),
                ),
                txid,
            ))
        })();
        let (signed, txid) = match signed {
            Ok(signed) => signed,
            Err(error) => return self.broker.host_fail(id, &format!("{error:#}")),
        };
        // SENT IN THE BACKGROUND, AND SIGNED: from here it is sent, and the
        // person is told of it when its answer is known
        // (`transaction_ended`), or that this run ended first. What was
        // refused above was not signed, and is not told.
        if let Some(words) = background {
            self.acting.insert(id, (seat, app, words));
        }
        // What `transact` says when the sender's auth service refuses the claim.
        let refused_key = format!("Authorization for {} -> ", self.user);
        // The block this client's state is of: the node tries the
        // transaction at that block or later, and not before.
        let after = self.push_after(seat);
        let shown = hex_of(&txid);
        crate::dev_log(&match after {
            Some(block) => {
                format!("transaction {shown}: pushed once, to be tried at or after block {block}")
            }
            None => format!("transaction {shown}: pushed once"),
        });
        // (Where it is one that counts for the command that runs, its
        // outcome is not known from here until its answer comes.)
        self.sent_meanwhile.pushed(id);
        self.push_signed(Signed {
            id,
            seat,
            bytes: signed,
            after,
            txid,
            refused_key,
            whose,
            first,
        });
    }

    /// A SIGNED TRANSACTION GOES TO THE NODE, with the token the session
    /// holds now and with that one alone ([`Node::fixed`]): what the
    /// session comes to hold while the push is at the node is not the
    /// token the node answers for. The node answers at once with the
    /// failure of its trial run, or when the transaction's block is
    /// published; its answer comes to the loop with the transaction as it
    /// was signed and the token the request went with ([`Msg::Pushed`]).
    fn push_signed(&mut self, signed: Signed) {
        let (node, tx) = (self.node.fixed(), self.tx.clone());
        tokio::spawn(async move {
            let answer = node.push(signed.bytes.clone(), signed.after).await;
            let _ = tx.send(Msg::Pushed {
                signed,
                carried: node.token.get(),
                answer,
            });
        });
    }

    /// WHAT THE NODE MADE OF A PUSHED TRANSACTION IS ITS PLUGIN'S ANSWER:
    /// every answer but "not tried, for want of a session" where there is
    /// a sign-in to renew for it ([`Driver::push_answered`]). A refusal is
    /// a refusal, "not tried" is said as that, and neither is sent again
    /// (see `NOT_TRIED`). One sent in the background has its person told
    /// here, as every end of one is told ([`Driver::transaction_ended`]).
    ///
    /// IT WAS SENT, WHATEVER THE NODE MADE OF IT: the terminal it was
    /// signed for is left the mark for its bar ([`Terminal::sent`]). Every
    /// transaction that was sent ends here and nowhere else, and one that
    /// was refused before it was sent never comes here.
    fn push_ended(&mut self, signed: Signed, answer: Result<crate::node::PushAnswer>) {
        use crate::node::PushAnswer;
        let Signed {
            id,
            seat,
            txid,
            refused_key,
            whose,
            first,
            ..
        } = signed;
        if let Some(terminal) = seat.and_then(|seat| self.terminals.get_mut(&seat)) {
            terminal.sent = true;
        }
        if let Ok(PushAnswer::NotTried(words) | PushAnswer::NoSession(words)) = &answer {
            crate::dev_log(&format!(
                "transaction {}: NOT TRIED by the node, and not sent again: {words}",
                hex_of(&txid)
            ));
        }
        // Refused for its sequence: this process's next one for the
        // account is above the chain's last, which the node named.
        if let (Some(first), Some(last)) = (first, sequence_refusal_of(&answer)) {
            psibase::next_sequence(first, TimePointSec::from_ticks(last as i64));
        }
        let (result, applied) = outcome_of(answer, txid, &refused_key, &whose);
        // (What the command that runs goes by, where this one counts for
        // it: the block it is in, or that no word came of it.)
        let no_word = result.as_ref().is_err_and(|error| {
            psibase_client_plugin::failure_parts(&format!("{error:#}")).0 == kind::UNKNOWN_OUTCOME
        });
        let block = applied.as_ref().map(|applied| applied.block.number);
        self.sent_meanwhile.ended(id, block, no_word);
        if let Some(applied) = applied {
            self.last_applied = Some(applied);
        }
        self.transaction_ended(id, result)
    }
}

/// What a terminal gave its broker process for its connection goes with
/// the connection ([`Driver::detach`]): the passphrase given beforehand,
/// and everything it lent of what psicl keeps (the kept passphrase of
/// the session's key, and the new one for a key to come). Dropped here;
/// the next terminal lends its own.
fn gone_with_the_terminal(passphrase: &mut Option<String>, kept: &mut crate::keep::Kept) {
    *passphrase = None;
    *kept = crate::keep::Kept::Nothing;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use psibase_client_plugin::NO_TERMINAL;

    #[test]
    fn a_subscriber_is_told_of_a_block_once() {
        let mut sub = Sub {
            call: 1,
            app: "tokens".into(),
            command: None,
            asked_again: 0,
            answered: Some(1332),
            at: None,
            request: Asks::default(),
            at_least: 0,
            told: 1332,
            compiled: None,
        };
        // Block 1333 holds the user's transaction: its events come first,
        // then the head's notice when the block is published.
        assert!(sub.tells_of(1333, 2));
        assert!(
            !sub.tells_of(1333, 0),
            "the block was announced with its events"
        );
        // A block with nothing for the subscription: its notice, once.
        assert!(sub.tells_of(1334, 0));
        assert!(!sub.tells_of(1334, 0));
        // Events are always delivered, and never move the block back.
        assert!(sub.tells_of(1334, 1));
        assert!(sub.tells_of(1333, 1));
        assert_eq!(sub.told, 1334);
        assert!(!sub.tells_of(1332, 0));
    }

    #[test]
    fn what_a_terminal_lent_is_dropped_when_it_detaches() {
        use crate::keep::{Kept, Lent};
        let mut passphrase = Some("given-beforehand".to_string());
        let mut kept = Kept::Lent(Lent {
            stored: vec![("alice".to_string(), "kept-for-alice".to_string())],
            fresh: Some("for-a-key-to-come".to_string()),
            in_file: false,
        });
        assert!(!kept.of("alice").is_empty() && kept.fresh().unwrap().is_some());
        // (`Driver::detach` calls exactly this for its `passphrase` and `kept`.)
        gone_with_the_terminal(&mut passphrase, &mut kept);
        assert!(passphrase.is_none() && matches!(kept, Kept::Nothing));
        assert!(
            kept.of("alice").is_empty() && kept.fresh().unwrap().is_none() && !kept.asks("bob"),
            "nothing is known, lent or asked for after it"
        );
    }

    /// The number of an account these tests name (the null account for the empty text).
    fn number(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    fn numbers(names: &[&str]) -> Vec<AccountNumber> {
        names.iter().map(|name| number(name)).collect()
    }

    /// Accounts, which a test says BY NAME: equal to a list of names that
    /// are the same accounts, in whatever order. (A hashed account's own
    /// text is not its name: `r-ethbridge` is `#oteeqas6isnaa`.)
    #[derive(Clone, PartialEq)]
    struct Accounts(Vec<AccountNumber>);

    /// (Shown as the texts of the numbers.)
    impl std::fmt::Debug for Accounts {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_list()
                .entries(self.0.iter().map(|account| account.to_string()))
                .finish()
        }
    }

    impl Accounts {
        fn of(mut accounts: Vec<AccountNumber>) -> Accounts {
            accounts.sort();
            Accounts(accounts)
        }
        fn len(&self) -> usize {
            self.0.len()
        }
    }

    impl<const N: usize> PartialEq<[&str; N]> for Accounts {
        fn eq(&self, names: &[&str; N]) -> bool {
            *self == Accounts::of(numbers(names))
        }
    }

    /// [`super::allowed_verifiers`], asked by name, of an app whose
    /// validator the chain says nothing of.
    fn allowed_verifiers(
        app: &str,
        owner: Option<&str>,
        packages: &[Installed],
        owners: &[(AccountNumber, AccountNumber)],
    ) -> Accounts {
        allowed_with(app, owner, packages, owners, ValidatorNow::default())
    }

    /// [`super::allowed_verifiers`], asked by name, with what the chain
    /// says of the app's validator.
    fn allowed_with(
        app: &str,
        owner: Option<&str>,
        packages: &[Installed],
        owners: &[(AccountNumber, AccountNumber)],
        validator: ValidatorNow,
    ) -> Accounts {
        Accounts::of(super::allowed_verifiers(
            number(app),
            owner.map(number),
            packages,
            owners,
            validator,
        ))
    }

    /// [`super::package_services`], asked by name.
    fn package_services(app: &str, owner: Option<&str>, packages: &[Installed]) -> Accounts {
        Accounts::of(super::package_services(
            number(app),
            owner.map(number),
            packages,
        ))
    }

    /// A package that installs every account it lists as a service.
    fn package(owner: &str, accounts: &[&str]) -> Installed {
        Installed {
            owner: number(owner),
            services: numbers(accounts),
            accounts: numbers(accounts),
        }
    }

    /// A package that only NAMES accounts (as `ReservedNames` does): it installs no service.
    fn reserving(owner: &str, accounts: &[&str]) -> Installed {
        Installed {
            owner: number(owner),
            accounts: numbers(accounts),
            services: Vec::new(),
        }
    }

    fn owned(pairs: &[(&str, &str)]) -> Vec<(AccountNumber, AccountNumber)> {
        pairs
            .iter()
            .map(|(account, owner)| (number(account), number(owner)))
            .collect()
    }

    /// The accounts that check a key's signature, as the one table of them
    /// has it (`psibase::verifier`, every checker of every key type): what
    /// no evidence may name. No name of one is written in these tests, so
    /// the table can move without them.
    fn key_checkers() -> Vec<&'static str> {
        psibase::KEY_TYPES
            .iter()
            .flat_map(|key_type| key_type.allowed_verifiers())
            .map(|account| -> &'static str { account.to_string().leak() })
            .collect()
    }

    #[test]
    fn an_apps_verify_services_are_its_own_account_and_its_owners_package_with_it_owned_by_that_owner_now(
    ) {
        let keys = key_checkers();
        let mut with_keys = vec!["ethbridge"];
        with_keys.extend(keys.iter().copied());
        let installed = [
            package("root", &["tokens", "r-tokens"]),
            package(
                "bridgeco",
                &["ethbridge", "r-ethbridge", "ethrelay", "verify-eth"],
            ),
            // Anybody may record a package under their OWN name that lists
            // somebody else's app beside a verify service of theirs.
            package("mallory", &["ethbridge", "verify-evil"]),
            // A package of the app's owner that does not list the app.
            package("bridgeco", &["btcbridge", "verify-btc"]),
            // A package that lists every key verifier with the app.
            package("bridgeco", &with_keys),
        ];
        let mut now = owned(&[
            ("ethbridge", "bridgeco"),
            ("r-ethbridge", "bridgeco"),
            ("ethrelay", "bridgeco"),
            ("verify-eth", "bridgeco"),
            ("verify-evil", "mallory"),
            ("verify-btc", "bridgeco"),
        ]);
        now.extend(keys.iter().map(|key| (number(key), number("bridgeco"))));
        assert_eq!(
            allowed_verifiers("ethbridge", Some("bridgeco"), &installed, &now),
            ["ethbridge", "ethrelay", "r-ethbridge", "verify-eth"],
            "its own account and its owner's package with it: not mallory's, not another package's, never a key verifier"
        );
        // An app the chain names no owner for, or one no package lists: itself alone.
        assert_eq!(
            allowed_verifiers("ethbridge", None, &installed, &now),
            ["ethbridge"]
        );
        assert_eq!(
            allowed_verifiers("shop", Some("bridgeco"), &installed, &now),
            ["shop"]
        );
        // An owner who is not the package's: nothing of that package.
        assert_eq!(
            allowed_verifiers("ethbridge", Some("mallory"), &installed, &now),
            ["ethbridge", "verify-evil"]
        );
        // An app that IS a key verifier does not get to name itself.
        for key in &keys {
            assert_eq!(
                allowed_verifiers(key, Some("root"), &[], &[]).len(),
                0,
                "{key}"
            );
        }

        // The package's row is of the day it was installed. An account
        // that has another owner NOW is not the app's any more...
        let sold = owned(&[
            ("r-ethbridge", "bridgeco"),
            ("ethrelay", "bridgeco"),
            ("verify-eth", "mallory"),
        ]);
        assert_eq!(
            allowed_verifiers("ethbridge", Some("bridgeco"), &installed, &sold),
            ["ethbridge", "ethrelay", "r-ethbridge"]
        );
        // ...nor one the chain names no owner for (it does not delegate)...
        let undelegated = owned(&[("ethrelay", "bridgeco")]);
        assert_eq!(
            allowed_verifiers("ethbridge", Some("bridgeco"), &installed, &undelegated),
            ["ethbridge", "ethrelay"]
        );
        // ...and with no owners read at all, only the app itself is left.
        assert_eq!(
            allowed_verifiers("ethbridge", Some("bridgeco"), &installed, &[]),
            ["ethbridge"]
        );
        // An owner read for an account the package does not list gives nothing.
        let stray = owned(&[("verify-btc", "bridgeco"), ("tokens", "bridgeco")]);
        assert_eq!(
            allowed_verifiers("ethbridge", Some("bridgeco"), &installed, &stray),
            ["ethbridge"]
        );
    }

    #[test]
    fn a_package_that_only_reserves_names_is_not_the_package_that_installed_the_app() {
        // The chain as DevDefault makes it (gofractally/psibase#2461): one owner, the real packages, and a
        // package that NAMES a thousand accounts, every app and every verifier among them, and installs none.
        let filler: Vec<String> = (0..1000).map(|n| format!("a{n:04}")).collect();
        let mut reserved: Vec<&str> = filler.iter().map(String::as_str).collect();
        reserved.extend([
            "relay",
            "verify-rly",
            "relay+1",
            "bridge",
            "r-bridge",
            "tokens",
            "zz-last",
            "verify-zz",
        ]);
        let keys = key_checkers();
        reserved.extend(keys.iter().copied());
        let installed = [
            reserving("root", &reserved),
            package("root", &["relay", "verify-rly", "relay+1"]),
            package("root", &["bridge", "r-bridge"]),
            // A verifier whose name sorts after everything else.
            package("root", &["zz-last", "verify-zz"]),
        ];
        let mut now: Vec<(AccountNumber, AccountNumber)> = reserved
            .iter()
            .map(|name| (number(name), number("root")))
            .collect();
        now.sort();
        // Relay may name verify-rly: its own package installs it. Nothing of the reserving package comes with it.
        // (Nor `relay+1`, which that package installs too: a sub-account is named for no package's word.)
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &installed, &now),
            ["relay", "verify-rly"]
        );
        // Bridge may NOT name verify-rly, though one package of its owner names both.
        assert_eq!(
            allowed_verifiers("bridge", Some("root"), &installed, &now),
            ["bridge", "r-bridge"]
        );
        // A name that sorts last is found: nothing is cut.
        assert_eq!(
            allowed_verifiers("zz-last", Some("root"), &installed, &now),
            ["verify-zz", "zz-last"]
        );
        // An account only the reserving package names has no package: itself.
        assert_eq!(
            allowed_verifiers("tokens", Some("root"), &installed, &now),
            ["tokens"]
        );
        // The reserving package ALONE gives nothing, in whichever order the chain lists it.
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &installed[..1], &now),
            ["relay"]
        );
        let mut reversed = installed.to_vec();
        reversed.reverse();
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &reversed, &now),
            ["relay", "verify-rly"]
        );
        // A key verifier is refused though a real package installs it beside the app
        // (every one of them here, each owned by the app's owner now).
        let mut beside = vec!["relay", "verify-rly"];
        beside.extend(keys.iter().copied());
        let with_key = [package("root", &beside)];
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &with_key, &now),
            ["relay", "verify-rly"]
        );
        // A service the package says it installs but does not list among its accounts (which is what
        // `postinstall` checks the ownership of) is not taken.
        let unlisted = [Installed {
            owner: number("root"),
            accounts: numbers(&["relay"]),
            services: numbers(&["relay", "verify-rly"]),
        }];
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &unlisted, &now),
            ["relay"]
        );
        // And the app itself must be INSTALLED by the package, not only named by it.
        let named = [Installed {
            owner: number("root"),
            accounts: numbers(&["relay", "verify-rly"]),
            services: numbers(&["verify-rly"]),
        }];
        assert_eq!(
            allowed_verifiers("relay", Some("root"), &named, &now),
            ["relay"]
        );
    }

    #[test]
    fn more_services_than_a_client_reads_is_a_refusal_with_words_and_nothing_is_cut() {
        let names: Vec<String> = (0..MAX_PACKAGE_SERVICES + 1)
            .map(|n| format!("svc{n:03}"))
            .collect();
        let mut listed: Vec<&str> = names.iter().map(String::as_str).collect();
        listed.push("big");
        let installed = [package("owner", &listed)];
        let services = super::package_services(number("big"), Some(number("owner")), &installed);
        // All of them: the app itself is not counted.
        assert_eq!(services.len(), MAX_PACKAGE_SERVICES + 1);
        assert_eq!(
            Accounts::of(services.clone()),
            Accounts::of(numbers(&listed[..MAX_PACKAGE_SERVICES + 1]))
        );
        let why = too_many_services("big", &services).expect("refused");
        assert_eq!(why, "the package of big installs 65 services beside it, more than the 64 a client reads: no verify service is taken to be big's");
        // At the bound: a list, whole.
        assert_eq!(
            too_many_services("big", &services[..MAX_PACKAGE_SERVICES]),
            None
        );
        let now: Vec<(AccountNumber, AccountNumber)> = names
            .iter()
            .map(|name| (number(name), number("owner")))
            .collect();
        assert_eq!(
            allowed_verifiers(
                "big",
                Some("owner"),
                &[package("owner", &listed[1..])],
                &now
            )
            .len(),
            MAX_PACKAGE_SERVICES + 1
        );
        assert_eq!(
            package_services(
                "ethbridge",
                Some("bridgeco"),
                &[package("bridgeco", &["ethbridge", "verify-eth"])]
            ),
            ["verify-eth"]
        );
    }

    #[test]
    fn an_owner_row_counts_only_while_auth_delg_is_the_accounts_auth_service() {
        let installed = [package(
            "bridgeco",
            &["ethbridge", "r-ethbridge", "ethrelay", "verify-eth"],
        )];
        let rows: Vec<(AccountNumber, AccountNumber)> = ["r-ethbridge", "ethrelay", "verify-eth"]
            .iter()
            .map(|a| (number(a), number("bridgeco")))
            .collect();
        let auth = |pairs: &[(&str, &str)]| -> Vec<(AccountNumber, AccountNumber)> {
            pairs.iter().map(|(a, s)| (number(a), number(s))).collect()
        };
        // All three still under auth-delg: all three are allowed.
        let all = auth(&[
            ("r-ethbridge", "auth-delg"),
            ("ethrelay", "auth-delg"),
            ("verify-eth", "auth-delg"),
        ]);
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                Some("bridgeco"),
                &installed,
                &owners_in_control(&rows, &all)
            ),
            ["ethbridge", "ethrelay", "r-ethbridge", "verify-eth"]
        );
        // verify-eth was moved to auth-sig: its row on auth-delg is still
        // there and still names bridgeco, and proves nothing. Refused.
        let moved = auth(&[
            ("r-ethbridge", "auth-delg"),
            ("ethrelay", "auth-delg"),
            ("verify-eth", "auth-sig"),
        ]);
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                Some("bridgeco"),
                &installed,
                &owners_in_control(&rows, &moved)
            ),
            ["ethbridge", "ethrelay", "r-ethbridge"]
        );
        // An auth service that could not be read (no row, no answer): refused.
        let unread = auth(&[("r-ethbridge", "auth-delg")]);
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                Some("bridgeco"),
                &installed,
                &owners_in_control(&rows, &unread)
            ),
            ["ethbridge", "r-ethbridge"]
        );
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                Some("bridgeco"),
                &installed,
                &owners_in_control(&rows, &[])
            ),
            ["ethbridge"]
        );
        // Another service whose name only begins the same is not auth-delg.
        let near = auth(&[("ethrelay", "auth-delg2"), ("verify-eth", "")]);
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                Some("bridgeco"),
                &installed,
                &owners_in_control(&rows, &near)
            ),
            ["ethbridge"]
        );
        // The app itself is always allowed; but ITS owner row counts by the
        // same rule: moved to auth-sig, it has no owner, so no package speaks for it.
        let app_row = [(number("ethbridge"), number("bridgeco"))];
        let owner_of = |service: &str| {
            owners_in_control(&app_row, &auth(&[("ethbridge", service)]))
                .pop()
                .map(|(_, owner)| owner.to_string())
        };
        assert_eq!(owner_of("auth-delg").as_deref(), Some("bridgeco"));
        assert_eq!(owner_of("auth-sig"), None);
        assert_eq!(
            allowed_verifiers(
                "ethbridge",
                owner_of("auth-sig").as_deref(),
                &installed,
                &owners_in_control(&rows, &all)
            ),
            ["ethbridge"]
        );
    }

    /// A chain for [`verifiers_asked`], answering as the four services
    /// do. `auth-delg` (packages/system/AuthDelegate/src/RAuthDelegate.cpp,
    /// `owner`) and `packages` (packages/user/Packages/src/RPackages.cpp,
    /// `installed`) give an account as the text of its number. `accounts`
    /// (packages/system/Accounts/src/RAccounts.cpp, `getAccount`) gives an
    /// auth service by its NAME, and finds an account by the text of its
    /// number or by the very name it is registered under (a sub-account's
    /// is its primary's name, `+` and its number). `setcode`
    /// (packages/system/SetCode/src/RSetCode.cpp, `code`) gives the code
    /// row of an account's NUMBER, whether or not there is such an
    /// account: its code hash in hex and its `vmType`; and its flags by
    /// their names WHERE A QUERY ASKS FOR THEM, as the service answers what
    /// it is asked. (No host asks a flag for evidence,
    /// gofractally/psibase#3275: a host that did would find them here, and
    /// decide by them as before.)
    struct Played {
        /// The accounts: the name each is registered under, its owner on
        /// `auth-delg` (empty: none) and its auth service.
        accounts: Vec<(&'static str, &'static str, &'static str)>,
        /// The installed packages: the owner, and the accounts, each of
        /// which the package installs as a service.
        packages: Vec<(&'static str, Vec<&'static str>)>,
        /// The code rows: the account, its code hash, its `vmType` and its
        /// flags.
        code: Vec<CodeRow>,
    }

    /// A code row of the played chain: the account, its code hash (hex),
    /// its `vmType` (0: what the chain runs) and the names of its flags.
    type CodeRow = (&'static str, &'static str, u8, Vec<&'static str>);

    impl Played {
        fn answer(&self, service: &str, query: &str) -> Result<serde_json::Value> {
            use serde_json::{json, Value};
            let said = |name: &str| number(name).to_string();
            if service == "packages" {
                let edges: Vec<Value> = self
                    .packages
                    .iter()
                    .map(|(owner, accounts)| {
                        let accounts: Vec<String> = accounts.iter().map(|a| said(a)).collect();
                        json!({"node": {"owner": said(owner), "accounts": accounts, "services": accounts}})
                    })
                    .collect();
                return Ok(json!({"installed": {
                    "edges": edges,
                    "pageInfo": {"hasNextPage": false, "endCursor": ""}
                }}));
            }
            let (field, opening) = match service {
                "auth-delg" => ("owner", "owner(account: \""),
                "accounts" => ("getAccount", "getAccount(accountName: \""),
                "setcode" => ("code", "code(account: \""),
                other => return Err(anyhow!("no service {other} is played")),
            };
            let mut data = serde_json::Map::new();
            let mut rest = query;
            while let Some(at) = rest.find(opening) {
                // (`aN: ` before a field names its answer; without, the field's own name does.)
                let alias = rest[..at]
                    .trim_end()
                    .strip_suffix(':')
                    .and_then(|before| before.rsplit(' ').next())
                    .unwrap_or(field)
                    .to_string();
                rest = &rest[at + opening.len()..];
                let text = &rest[..rest.find('"').unwrap()];
                let row = self
                    .accounts
                    .iter()
                    .find(|(name, _, _)| account_said(text) == Some(number(name)));
                let code = self
                    .code
                    .iter()
                    .find(|(name, _, _, _)| account_said(text) == Some(number(name)));
                let answer = match (service, row) {
                    ("setcode", _) => match code {
                        Some((_, hash, kind, flags)) if query.contains("flags") => {
                            json!({"codeHash": hash, "vmType": kind, "flags": flags})
                        }
                        Some((_, hash, kind, _)) => json!({"codeHash": hash, "vmType": kind}),
                        None => Value::Null,
                    },
                    ("auth-delg", Some((_, owner, _))) if !owner.is_empty() => {
                        json!({"owner": said(owner)})
                    }
                    ("accounts", Some((name, _, auth)))
                        if text.starts_with('#') || text == *name =>
                    {
                        json!({"authService": auth})
                    }
                    _ => Value::Null,
                };
                data.insert(alias, answer);
            }
            Ok(Value::Object(data))
        }

        /// What [`verifiers_asked`] makes of this chain for the app a
        /// person named.
        async fn verifiers(&self, app: &str) -> Accounts {
            let ask = |service: &'static str, query: String| {
                let answer = self.answer(service, &query);
                async move { answer }
            };
            Accounts::of(verifiers_asked(ask, app).await.unwrap())
        }

        /// What [`verifiers_asked`] asks `setcode` of this chain for the
        /// app a person named: the text of each query, in order.
        async fn code_asked(&self, app: &str) -> Vec<String> {
            let asked = std::cell::RefCell::new(Vec::new());
            let ask = |service: &'static str, query: String| {
                if service == "setcode" {
                    asked.borrow_mut().push(query.clone());
                }
                let answer = self.answer(service, &query);
                async move { answer }
            };
            verifiers_asked(ask, app).await.unwrap();
            asked.into_inner()
        }
    }

    // THE SCHEMA THE AUTH-DELG QUERY SERVICE PUBLISHES, MET BY THIS HOST'S
    // COMPILER (pql.rs) AND BY THE TEXTS [`verifiers_asked`] SENDS.
    //
    // The service's own test writes two files, and both are READ FROM THE
    // TREE here, so that a schema or a text that changes there is met here
    // with no copy to forget:
    //   packages/system/AuthDelegate/schema.bin
    //       what `GET /pql-schema` answers
    //   packages/system/AuthDelegate/test/vectors/owner-pql.json
    //       for each of the five texts sent to the service: the request
    //       the text compiles to, and the whole answer of the service
    // The browser's host is held to the same two files
    // (packages/user/Supervisor/ui/src/host/auth-delg-schema.test.ts).
    mod the_auth_delg_schema {
        use super::*;
        use crate::pql::{compile, published, Answer, Compiled, Text};
        use serde_json::{json, Value};

        const HELD: &str = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/system/AuthDelegate"
        );

        /// A case of the held file: which of the five texts it is, the
        /// names it asks for, the text, and its request and answer in hex.
        struct Case {
            shape: String,
            accounts: Vec<String>,
            query: String,
            request: String,
            answer: String,
        }

        fn held() -> Vec<Case> {
            let file = std::fs::read(format!("{HELD}/test/vectors/owner-pql.json")).unwrap();
            let file: Value = serde_json::from_slice(&file).unwrap();
            let text = |case: &Value, member: &str| case[member].as_str().unwrap().to_string();
            let names = |case: &Value| -> Vec<String> {
                let names = case["accounts"].as_array().unwrap().iter();
                names
                    .map(|name| name.as_str().unwrap().to_string())
                    .collect()
            };
            let cases = file["cases"].as_array().unwrap().iter();
            cases
                .map(|case| Case {
                    shape: text(case, "shape"),
                    accounts: names(case),
                    query: text(case, "query"),
                    request: text(case, "request"),
                    answer: text(case, "answer"),
                })
                .collect()
        }

        fn case(shape: &str) -> Case {
            held().into_iter().find(|case| case.shape == shape).unwrap()
        }

        /// `text` compiled against the held schema. A text that does not
        /// compile fails the test with the compiler's words.
        fn compiled(text: &str) -> Compiled {
            let schema = std::fs::read(format!("{HELD}/schema.bin")).unwrap();
            let schema = published(&schema).expect("the held file is a schema");
            match compile(&schema, text) {
                Ok(Text::Compiled(compiled)) => compiled,
                Ok(Text::Answered(_)) => panic!("{text}: answered from the schema"),
                Err(why) => panic!("{text}: {why}"),
            }
        }

        #[test]
        fn the_held_file_has_the_five_texts_one_of_each_shape() {
            let shapes: Vec<String> = held().into_iter().map(|case| case.shape).collect();
            assert_eq!(shapes, ["a", "b", "c", "d", "e"]);
        }

        /// What this host posts for each text is the held request, byte
        /// for byte (as hex text: a failure shows where two differ).
        #[test]
        fn each_text_compiles_to_the_held_request() {
            let (made, held): (Vec<_>, Vec<_>) = held()
                .into_iter()
                .map(|case| {
                    let body = hex_text(&compiled(&case.query).body);
                    ((case.shape.clone(), body), (case.shape, case.request))
                })
                .unzip();
            assert_eq!(made, held);
        }

        /// The file's rule lines, as values: an account's owner and the
        /// auth service of that owner; `None`: it has no owner.
        fn said(account: &str) -> Option<(&'static str, &'static str)> {
            match account {
                "alice" => Some(("bob", "auth-sig")),
                "carol" => Some(("alice", "auth-delg")),
                "bob" | "nobody" => None,
                other => panic!("the rule lines say nothing of {other}"),
            }
        }

        /// Under which name each shape's text asks for its `n`th account's
        /// owner, and for the auth service of that owner.
        fn named(shape: &str, n: usize) -> (String, Option<String>) {
            match shape {
                "a" => ("owner".to_string(), Some("ownerAuth".to_string())),
                "b" => (format!("o{n}"), Some(format!("a{n}"))),
                "c" | "e" => ("owner".to_string(), None),
                "d" => (format!("a{n}"), None),
                other => panic!("the held file has no shape {other}"),
            }
        }

        /// The GraphQL answer to a case's text, by the rule lines: a field
        /// for each name asked.
        fn answer_of(case: &Case) -> Value {
            let mut data = serde_json::Map::new();
            for (n, account) in case.accounts.iter().enumerate() {
                let (owner, owner_auth) = named(&case.shape, n);
                let said = said(account);
                let record = said.map_or(Value::Null, |(owner, _)| json!({ "owner": owner }));
                data.insert(owner, record);
                if let Some(owner_auth) = owner_auth {
                    data.insert(
                        owner_auth,
                        said.map_or(Value::Null, |(_, auth)| json!(auth)),
                    );
                }
            }
            json!({ "data": data })
        }

        /// What this host hands back for each held answer is the GraphQL
        /// answer the rule lines describe.
        #[test]
        fn each_held_answer_is_read_as_the_rule_lines_say() {
            let (read, said): (Vec<_>, Vec<_>) = held()
                .into_iter()
                .map(|case| {
                    let json = match compiled(&case.query).answer(&unhex(&case.answer)) {
                        Ok(Answer::Json(json)) => json,
                        Ok(Answer::OtherSchema) => panic!("text {}: other definitions", case.shape),
                        Err(why) => panic!("text {}: {why}", case.shape),
                    };
                    let read: Value = serde_json::from_slice(&json).unwrap();
                    let said = answer_of(&case);
                    ((case.shape.clone(), read), (case.shape, said))
                })
                .unzip();
            assert_eq!(read, said);
        }

        /// What [`verifiers_asked`] asks `auth-delg` for `app`, in order, on
        /// a chain where `root` owns every account under `auth-delg` and
        /// one package of root's installs `installs`.
        async fn asked_of_auth_delg(app: &str, installs: &[&str]) -> Vec<String> {
            let asked = std::cell::RefCell::new(Vec::new());
            let ask = |service: &'static str, query: String| {
                let answer: Result<Value> = Ok(match service {
                    "packages" => json!({ "installed": {
                        "edges": [{ "node": {
                            "owner": "root",
                            "accounts": installs,
                            "services": installs
                        } }],
                        "pageInfo": { "hasNextPage": false }
                    } }),
                    "auth-delg" => {
                        asked.borrow_mut().push(query);
                        json!({ "owner": { "owner": "root" } })
                    }
                    _ => json!({ "getAccount": { "authService": "auth-delg" } }),
                });
                async move { answer }
            };
            verifiers_asked(ask, app).await.unwrap();
            asked.into_inner()
        }

        /// The text this host asks an app's owner with is the held text c.
        #[tokio::test]
        async fn an_apps_owner_is_asked_with_the_held_text_c() {
            let case = case("c");
            let asked = asked_of_auth_delg(&case.accounts[0], &[]).await;
            assert_eq!(asked, [case.query]);
        }

        /// The text this host asks the owners of a package's services with
        /// is the held text d, with the held names in the places of the
        /// services'. The host asks about the services ONE package
        /// installs beside the app: each once, in the order of their
        /// numbers. The held text asks about four names over and over. So
        /// the package here installs as many services as the held text has
        /// names, and the text the host makes is compared with the held one
        /// after each service's name in it is swapped for the held name of
        /// the same place.
        #[tokio::test]
        async fn a_packages_services_owners_are_asked_with_the_held_text_d() {
            let case = case("d");
            let letters = ["a", "b", "c", "d", "e", "f", "g", "h"];
            let names: Vec<String> = (0..case.accounts.len())
                .map(|n| format!("svc{}{}", letters[n / 8], letters[n % 8]))
                .collect();
            let mut installs = vec!["shop"];
            installs.extend(names.iter().map(String::as_str));
            // (The app's own owner first; the text after it is the one of the services.)
            let asked = asked_of_auth_delg("shop", &installs).await;
            let mut services: Vec<AccountNumber> = names.iter().map(|name| number(name)).collect();
            services.sort();
            let made = services.iter().zip(&case.accounts).fold(
                asked.get(1).cloned().unwrap_or_default(),
                |text, (service, held)| {
                    text.replacen(&format!("\"{service}\""), &format!("\"{held}\""), 1)
                },
            );
            assert_eq!(made, case.query);
        }
    }

    /// Hashed, as every name of 24 characters is.
    const LONG: &str = "abcdefghijklmnopqrstuvwx";

    // An app whose name is hashed (`tkbznonku`): a person and a plugin
    // call it by its name, and the chain's rows by the text of its number
    // (`#lahl5g6q6hxia`). One account: its package is the one that lists
    // its NUMBER, and that package's verify service is the app's.
    #[tokio::test]
    async fn a_hashed_apps_package_is_found_by_the_apps_number() {
        assert_eq!(number("tkbznonku").to_string(), "#lahl5g6q6hxia");
        assert!(!number("tkaghnhqw").is_hashed());
        let chain = Played {
            accounts: vec![
                ("tkaghnhqw", "", "auth-sig"),
                ("tkbznonku", "tkaghnhqw", "auth-delg"),
                ("verify-tkb", "tkaghnhqw", "auth-delg"),
                ("shop", "tkaghnhqw", "auth-delg"),
                ("verify-shop", "tkaghnhqw", "auth-delg"),
            ],
            packages: vec![
                ("tkaghnhqw", vec!["shop", "verify-shop"]),
                ("tkaghnhqw", vec!["tkbznonku", "verify-tkb"]),
            ],
            code: Vec::new(),
        };
        assert_eq!(
            chain.verifiers("tkbznonku").await,
            ["tkbznonku", "verify-tkb"]
        );
        // (And an app with a readable name, as before.)
        assert_eq!(chain.verifiers("shop").await, ["shop", "verify-shop"]);
    }

    // A verify service whose name is hashed is asked about like any
    // other: its owner now, and its auth service now. Owned by the app's
    // owner under auth-delg it is the app's; sold, or moved to another
    // auth service, it is not. None is dropped for what its text looks like.
    #[tokio::test]
    async fn a_hashed_verify_service_is_asked_about_like_any_other() {
        let (sold, moved) = ("abcdefghijklmnopqrstuvwy", "abcdefghijklmnopqrstuvwz");
        for name in [LONG, sold, moved, "tkbznonku"] {
            assert!(number(name).is_hashed(), "{name}");
        }
        let chain = Played {
            accounts: vec![
                ("tkaghnhqw", "", "auth-sig"),
                ("shop", "tkaghnhqw", "auth-delg"),
                (LONG, "tkaghnhqw", "auth-delg"),
                ("tkbznonku", "tkaghnhqw", "auth-delg"),
                (sold, "mallory", "auth-delg"),
                (moved, "tkaghnhqw", "auth-sig"),
            ],
            packages: vec![("tkaghnhqw", vec!["shop", LONG, "tkbznonku", sold, moved])],
            code: Vec::new(),
        };
        assert_eq!(chain.verifiers("shop").await, ["shop", LONG, "tkbznonku"]);
    }

    // ---- an app's own validator: `<app>+255` (gofractally/psibase#2954) ----

    /// Apps and the validator of each: one whose name its number gives
    /// back, and two that are hashed.
    const OWN: [(&str, &str); 3] = [
        ("ethrelay", "ethrelay+255"),
        ("tkbznonku", "tkbznonku+255"),
        (LONG, "abcdefghijklmnopqrstuvwx+255"),
    ];

    /// A code hash as `setcode` says one, and the hash of a row without code.
    const SOME_CODE: &str = "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AA4";
    const NO_CODE: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    /// As long as a hash, and none.
    const NO_HASH: &str = "8F434346648F6B96DF89DDA901C5176B10A6D83961DD3C1AC88B59B2DC327AAG";

    /// An app that was deployed from a folder, and what the chain says of
    /// its validator: no owner on `auth-delg` and no package (a folder's
    /// deploy records none); the validator's account, or none; its code
    /// row (its hash, its `vmType` and its flags), or none.
    fn a_folder(
        (app, validator): (&'static str, &'static str),
        exists: bool,
        code: Option<(&'static str, u8, &[&'static str])>,
    ) -> Played {
        let mut accounts = vec![(app, "", "auth-sig")];
        if exists {
            accounts.push((validator, "", "auth-sig"));
        }
        Played {
            accounts,
            packages: Vec::new(),
            code: code
                .map(|(hash, kind, flags)| (validator, hash, kind, flags.to_vec()))
                .into_iter()
                .collect(),
        }
    }

    // An app folder's validator (the file its manifest gives `"+255"`, the code of the
    // app's sub-account 255) is its app's own plugin's to name where the
    // chain says NOW that the account exists and that it holds code the
    // chain runs. NO FLAG IS ASKED (gofractally/psibase#3275): a validator
    // whose code row carries no flag at all is named, as one is that
    // carries the flag of the chain's own verify services.
    #[tokio::test]
    async fn an_apps_validator_is_its_plugins_to_name_flagged_or_not() {
        for own in OWN {
            let (app, validator) = own;
            assert_eq!(number(validator).value, number(app).value + 255);
            assert_eq!(number(app).is_hashed(), app != "ethrelay");
            // No flag: what an app's validator has on a chain of today.
            let chain = a_folder(own, true, Some((SOME_CODE, 0, &[])));
            assert_eq!(chain.verifiers(app).await, [app, validator], "{app}");
            // (A hash in small letters; and flags, the chain's own verify
            // services' among them: they are not asked for.)
            let flags = ["allowSubjectiveMode", "isVerify", "allowCallbackMode"];
            let small: &'static str = SOME_CODE.to_lowercase().leak();
            let chain = a_folder(own, true, Some((small, 0, &flags)));
            assert_eq!(chain.verifiers(app).await, [app, validator], "{app}");
        }
        // Beside what the app's package installed with it under its owner.
        let chain = Played {
            accounts: vec![
                ("bridgeco", "", "auth-sig"),
                ("ethrelay", "bridgeco", "auth-delg"),
                ("verify-rly", "bridgeco", "auth-delg"),
                ("ethrelay+255", "", "auth-sig"),
            ],
            packages: vec![("bridgeco", vec!["ethrelay", "verify-rly"])],
            code: vec![("ethrelay+255", SOME_CODE, 0, vec!["isVerify"])],
        };
        assert_eq!(
            chain.verifiers("ethrelay").await,
            ["ethrelay", "ethrelay+255", "verify-rly"]
        );
    }

    // The rule itself: the two things the chain says, both of them, and
    // the app's own sub-account 255 and no other account.
    #[test]
    fn an_apps_validator_is_named_where_it_exists_and_has_code() {
        let all = ValidatorNow {
            exists: true,
            has_code: true,
        };
        for (app, validator) in OWN {
            assert_eq!(
                allowed_with(app, None, &[], &[], all),
                [app, validator],
                "{app}"
            );
            for lacking in [
                ValidatorNow {
                    exists: false,
                    ..all
                },
                ValidatorNow {
                    has_code: false,
                    ..all
                },
                ValidatorNow::default(),
            ] {
                assert_eq!(
                    allowed_with(app, None, &[], &[], lacking),
                    [app],
                    "{app}, {lacking:?}"
                );
            }
        }
        // A sub-account is no app: its 255 is its primary's, not its own.
        assert_eq!(
            allowed_with("ethrelay+7", None, &[], &[], all),
            ["ethrelay+7"]
        );
        // The broker spells a validator as the chain numbers it.
        assert_eq!(
            psibase_broker::broker::VALIDATOR_SUFFIX,
            format!("+{}", psibase::app_folder::VALIDATOR_SUB)
        );
        // A key verifier the app's package installed stays out beside it.
        let keys = key_checkers();
        let mut listed = vec!["ethrelay", "verify-rly"];
        listed.extend(keys.iter().copied());
        let mut now = owned(&[("verify-rly", "bridgeco")]);
        now.extend(keys.iter().map(|key| (number(key), number("bridgeco"))));
        assert_eq!(
            allowed_with(
                "ethrelay",
                Some("bridgeco"),
                &[package("bridgeco", &listed)],
                &now,
                all
            ),
            ["ethrelay", "ethrelay+255", "verify-rly"]
        );
    }

    // Not where the account does not exist, has no code, or has code of
    // another kind than the chain runs: each scene lacks one thing, and a
    // flag on the row makes up for none of them.
    #[tokio::test]
    async fn a_validator_with_no_account_or_no_code_the_chain_runs_is_not_named() {
        for own in OWN {
            let (app, _) = own;
            let flagged: (&str, u8, &[&str]) = (SOME_CODE, 0, &["isVerify"]);
            // No such account, though a code row of its number is there,
            // and flagged (`setcode.setFlags` writes a row for any number).
            let chain = a_folder(own, false, Some(flagged));
            assert_eq!(chain.verifiers(app).await, [app], "{app}");
            // The account, and no code row.
            let chain = a_folder(own, true, None);
            assert_eq!(chain.verifiers(app).await, [app], "{app}");
            // A flagged row without code, and one whose hash is no hash.
            for hash in [NO_CODE, "8F43", NO_HASH, ""] {
                let chain = a_folder(own, true, Some((hash, 0, &["isVerify"])));
                assert_eq!(chain.verifiers(app).await, [app], "{app}, {hash:?}");
            }
            // Flagged code of another kind than the chain runs.
            for kind in [1, 255] {
                let chain = a_folder(own, true, Some((SOME_CODE, kind, &["isVerify"])));
                assert_eq!(chain.verifiers(app).await, [app], "{app}, vmType {kind}");
            }
        }
    }

    // A VALIDATOR THE CHAIN DOES NOT FLAG IS NAMED (this test said the
    // opposite, as `a_validator_the_chain_does_not_flag_is_not_named`,
    // while a host asked the flag `isVerify` for evidence;
    // gofractally/psibase#3275 took that away): code with no flag, with
    // every other flag, and with what only looks like the flag.
    #[tokio::test]
    async fn a_validator_the_chain_does_not_flag_is_named() {
        for own in OWN {
            let (app, validator) = own;
            let others = ["isPrivileged", "allowSubjectiveMode", "allowCallbackMode"];
            let near = ["isverify", "isVerify ", "IsVerify", "isVerifyService"];
            for flags in [&[][..], &others[..], &near[..]] {
                let chain = a_folder(own, true, Some((SOME_CODE, 0, flags)));
                assert_eq!(
                    chain.verifiers(app).await,
                    [app, validator],
                    "{app}, {flags:?}"
                );
            }
        }
    }

    // WHAT A HOST ASKS `setcode` OF AN APP'S VALIDATOR: its code's hash and
    // its kind, and NO FLAG, of a row that has one. (The tests above hold
    // what is decided; this one what is asked.)
    #[tokio::test]
    async fn the_validators_code_is_asked_for_by_its_hash_and_its_kind_and_no_flag() {
        let chain = a_folder(OWN[0], true, Some((SOME_CODE, 0, &["isVerify"])));
        assert_eq!(
            chain.code_asked("ethrelay").await,
            [r#"query { code(account: "ethrelay+255") { codeHash vmType } }"#]
        );
    }

    // No other sub-account of the app is asked about: `+1` and `+254`
    // exist and are flagged, and are on no list.
    #[tokio::test]
    async fn no_other_sub_account_of_an_app_is_its_validator() {
        let mut chain = Played {
            accounts: vec![
                ("ethrelay", "", "auth-sig"),
                ("ethrelay+1", "", "auth-sig"),
                ("ethrelay+254", "", "auth-sig"),
            ],
            packages: Vec::new(),
            code: vec![
                ("ethrelay+1", SOME_CODE, 0, vec!["isVerify"]),
                ("ethrelay+254", SOME_CODE, 0, vec!["isVerify"]),
            ],
        };
        assert_eq!(chain.verifiers("ethrelay").await, ["ethrelay"]);
        chain.accounts.push(("ethrelay+255", "", "auth-sig"));
        chain
            .code
            .push(("ethrelay+255", SOME_CODE, 0, vec!["isVerify"]));
        assert_eq!(
            chain.verifiers("ethrelay").await,
            ["ethrelay", "ethrelay+255"]
        );
    }

    // Another app's validator is on no other app's list (the bridge's
    // plugin naming `ethrelay+255`): not though one owner has both apps and
    // one package installed both, and not though that package lists the
    // sub-accounts themselves and `auth-delg` gives each the apps' owner.
    // A sub-account is named for no package's word: the app's own, by what
    // the chain says of its code, and none else.
    #[tokio::test]
    async fn another_apps_validator_is_on_no_other_apps_list() {
        let chain = Played {
            accounts: vec![
                ("bridgeco", "", "auth-sig"),
                ("ethbridge", "bridgeco", "auth-delg"),
                ("ethrelay", "bridgeco", "auth-delg"),
                ("verify-eth", "bridgeco", "auth-delg"),
                ("ethrelay+255", "", "auth-sig"),
                ("ethbridge+255", "", "auth-sig"),
            ],
            packages: vec![("bridgeco", vec!["ethbridge", "ethrelay", "verify-eth"])],
            code: vec![
                ("ethrelay+255", SOME_CODE, 0, vec!["isVerify"]),
                ("ethbridge+255", SOME_CODE, 0, vec!["isVerify"]),
            ],
        };
        // (The bridge has its own, and the relay's is flagged as the
        // bridge's is: the bridge's list has the one and not the other.)
        assert_eq!(
            chain.verifiers("ethbridge").await,
            ["ethbridge", "ethbridge+255", "ethrelay", "verify-eth"]
        );
        let chain = Played {
            accounts: vec![
                ("bridgeco", "", "auth-sig"),
                ("ethbridge", "bridgeco", "auth-delg"),
                ("ethrelay", "bridgeco", "auth-delg"),
                ("verify-eth", "bridgeco", "auth-delg"),
                ("ethrelay+255", "bridgeco", "auth-delg"),
                ("ethbridge+255", "bridgeco", "auth-delg"),
                ("ethbridge+7", "bridgeco", "auth-delg"),
            ],
            packages: vec![(
                "bridgeco",
                vec![
                    "ethbridge",
                    "ethrelay",
                    "verify-eth",
                    "ethrelay+255",
                    "ethbridge+255",
                    "ethbridge+7",
                ],
            )],
            code: vec![
                ("ethrelay+255", SOME_CODE, 0, vec!["isVerify"]),
                ("ethbridge+255", SOME_CODE, 0, Vec::new()),
                ("ethbridge+7", SOME_CODE, 0, vec!["isVerify"]),
            ],
        };
        // (The bridge's own validator is named with no flag on it; the
        // relay's and the bridge's `+7` are flagged, and are named for no
        // flag, no package's word and nothing `auth-delg` says.)
        assert_eq!(
            chain.verifiers("ethbridge").await,
            ["ethbridge", "ethbridge+255", "ethrelay", "verify-eth"]
        );
    }

    /// The chain's key verifiers, as the `psibase` crate lists them for
    /// each key type, are all in the runtime's `KEY_VERIFIERS` (what no
    /// evidence may name). A key type added there, with its verifier,
    /// fails here until the verifier is added to that list.
    #[test]
    fn every_verifier_of_every_key_type_is_a_key_verifier_no_evidence_names() {
        use psibase::KeyType;
        let every = [KeyType::Secp256k1, KeyType::Secp256r1, KeyType::Secp384r1];
        for key_type in every {
            // No wildcard: a new key type does not compile until it is in `every`.
            match key_type {
                KeyType::Secp256k1 | KeyType::Secp256r1 | KeyType::Secp384r1 => {}
            }
            for verifier in key_type.allowed_verifiers() {
                assert!(
                    key_verifier(*verifier),
                    "{verifier} verifies keys ({key_type:?}) and is not in KEY_VERIFIERS"
                );
            }
        }
        // And the list has no other account: each one in it verifies some type of key. (By number.)
        for listed in psibase_client_plugin::host::KEY_VERIFIERS {
            assert!(
                every.iter().any(|key_type| key_type
                    .allowed_verifiers()
                    .iter()
                    .any(|verifier| verifier == listed)),
                "{listed} is in KEY_VERIFIERS and verifies no type of key"
            );
        }
    }

    // -----------------------------------------------------------------
    // Several terminals on one driver (a broker process)

    use crate::views::tests::Fake;
    use psibase_broker::broker::{Asker, Joined, TxAction};
    use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, VIEWS};

    /// A home in a directory of this test's own, removed with it.
    pub(crate) struct OwnHome(pub(crate) PathBuf);
    impl Drop for OwnHome {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The driver of alice's broker process with the plugin of `shop`,
    /// and its views. Nothing here reaches a node or a vault.
    /// A FUTURE, AND HOW OFTEN IT WAS POLLED. Run as a task of its own
    /// (`spawn_local`), it is polled when something wakes it and at no
    /// other time: a loop that waits for what can come is not polled
    /// while nothing happens, and one that wakes on a clock is.
    pub(crate) struct Polled<F> {
        inner: std::pin::Pin<Box<F>>,
        polls: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl<F: std::future::Future> Polled<F> {
        pub(crate) fn of(inner: F) -> (Self, std::rc::Rc<std::cell::Cell<u64>>) {
            let polls = std::rc::Rc::new(std::cell::Cell::new(0));
            let polled = Polled {
                inner: Box::pin(inner),
                polls: polls.clone(),
            };
            (polled, polls)
        }
    }

    impl<F: std::future::Future> std::future::Future for Polled<F> {
        type Output = F::Output;
        fn poll(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<F::Output> {
            self.polls.set(self.polls.get() + 1);
            self.inner.as_mut().poll(cx)
        }
    }

    /// Whether the task `polls` counts for CAME TO REST: for a second and
    /// a half nothing woke it. (Time has to pass to see that nothing
    /// happens in it. Looked for up to four times: what the task's start
    /// left behind may wake it once more.)
    pub(crate) async fn at_rest(polls: &std::rc::Rc<std::cell::Cell<u64>>) -> bool {
        at_rest_within(polls, 4).await
    }

    /// The same, looked for `times` times at most: for a task that has
    /// only so long before something is due to wake it.
    pub(crate) async fn at_rest_within(
        polls: &std::rc::Rc<std::cell::Cell<u64>>,
        times: u32,
    ) -> bool {
        for _ in 0..times {
            let before = polls.get();
            tokio::time::sleep(Duration::from_millis(1500)).await;
            if polls.get() == before {
                return true;
            }
        }
        false
    }

    pub(crate) fn a_driver(name: &str, outside: bool) -> (Driver, Fake, OwnHome) {
        a_driver_of(name, outside, "alice", "shop")
    }

    /// The same for `user`, with the plugin of `app`. THE HOME IS THIS
    /// CALL'S OWN: the folder's name holds the process's id, a count of
    /// the calls made in it, and `name`. Tests run side by side in one
    /// process and each removes its home when it ends: two that hand in
    /// one name do not share one.
    fn a_driver_of(name: &str, outside: bool, user: &str, app: &str) -> (Driver, Fake, OwnHome) {
        static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "psicl-driver-test-{}-{call}-{name}",
            std::process::id()
        ));
        a_driver_at(dir, outside, user, app)
    }

    /// FAULT CAUGHT (planted alone, seen to fail here, taken out): the
    /// count left out of the folder's name.
    #[tokio::test]
    async fn two_drivers_made_under_one_name_have_homes_of_their_own() {
        let (_one, _, first) = a_driver("one-name", false);
        let (_two, _, second) = a_driver("one-name", false);
        assert_ne!(first.0, second.0);
    }

    /// The same on the home `dir` (for a test that binds a socket in it:
    /// a socket's path has a small bound, and the test gives a short one).
    pub(crate) fn a_driver_at(
        dir: PathBuf,
        outside: bool,
        user: &str,
        app: &str,
    ) -> (Driver, Fake, OwnHome) {
        std::fs::create_dir_all(&dir).unwrap();
        let home = Home(dir.clone());
        let api = "http://psibase.localhost:1/";
        let apps = Apps::at(
            crate::wasm::engine().unwrap(),
            HashMap::new(),
            crate::apps::NodeArgs {
                api: api.to_string(),
                proxy: None,
                ca: None,
                local: false,
                token: Default::default(),
            },
            home.clone(),
        );
        let mut driver = Driver::new(
            apps,
            Node::new(api, None, None, false).unwrap(),
            home,
            user,
            "c0ffee",
            None,
        );
        if outside {
            driver.run_views_outside();
        }
        let plugin = Fake::default();
        assert!(driver.broker.add_plugin(app, Box::new(plugin.clone())));
        driver.settle();
        (driver, plugin, OwnHome(dir))
    }

    /// The same with two terminals attached (1 and 2), each with `shop`'s view.
    fn two_terminals(name: &str) -> (Driver, Fake, Fake, Fake, OwnHome) {
        let (mut driver, plugin, home) = a_driver(name, true);
        let (one, two) = (Fake::default(), Fake::default());
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, "shop", Box::new(one.clone()));
        driver.open_view(2, "shop", Box::new(two.clone()));
        driver.settle();
        (driver, plugin, one, two, home)
    }

    // -----------------------------------------------------------------
    // A pair that keeps itself going through the host

    /// The app of such a pair, played.
    pub(crate) const PAIR: &str = "pair";

    /// The turns of one burst ([`Driver::settle`]): the broker's figure.
    const BURST: u64 = psibase_broker::broker::MAX_IN_A_PASS as u64;

    /// AN APP'S PLUGIN AND VIEW THAT KEEP EACH OTHER GOING THROUGH THE
    /// HOST, played: the plugin answers each read and says an event with
    /// it, and the view, run outside the broker for a terminal, reads
    /// again at each event. One read, its answer and the event are one
    /// turn of [`Driver::settle`], and no turn is the last. THE PAIR HAS
    /// AN END OF ITS OWN: no read is made once `most` events came, so that
    /// a case in which nothing else ends the pair ends too, and says so.
    #[derive(Clone)]
    pub(crate) struct Pair {
        most: u64,
        /// The number of each event the view was handed, as they came.
        events: std::rc::Rc<std::cell::RefCell<Vec<u64>>>,
        /// Said when the last of them came.
        over: std::rc::Rc<tokio::sync::Notify>,
    }

    impl Pair {
        /// The pair under `driver`, its view on the terminal `seat`: it
        /// goes round from the driver's next turn.
        pub(crate) fn goes_round(driver: &mut Driver, seat: SeatId, most: u64) -> Pair {
            let pair = Pair {
                most,
                events: Default::default(),
                over: Default::default(),
            };
            assert!(driver
                .broker
                .add_plugin(PAIR, Box::new(PairPlugin { said: 0 })));
            driver.open_view(seat, PAIR, Box::new(PairView(pair.clone())));
            pair
        }

        /// How often the pair went round: the events its view was handed.
        pub(crate) fn rounds(&self) -> u64 {
            self.events.borrow().len() as u64
        }

        /// The pair's own end came.
        async fn ended(&self) {
            self.over.notified().await
        }
    }

    struct PairPlugin {
        said: u64,
    }

    impl psibase_broker::ModuleIo for PairPlugin {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            // (Only a read is answered: not its login, not an answer.)
            if envelope.request == 0 || envelope.in_reply_to.is_some() {
                return Ok(vec![]);
            }
            self.said += 1;
            Ok(vec![
                Envelope {
                    instance: envelope.instance,
                    in_reply_to: Some(envelope.request),
                    method: psibase_client_plugin::envelope::OK.to_string(),
                    ..Envelope::default()
                },
                Envelope {
                    instance: envelope.instance,
                    to: VIEWS.to_string(),
                    method: "changed".to_string(),
                    body: psio::to_pssz(&self.said),
                    ..Envelope::default()
                },
            ])
        }
    }

    struct PairView(Pair);

    impl psibase_broker::ModuleIo for PairView {
        fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
            let Pair { most, events, over } = &self.0;
            match (envelope.in_reply_to, envelope.method.as_str()) {
                // (Its first read is made when it is started.)
                (None, psibase_client_plugin::envelope::LOGIN) => {}
                (None, "changed") => {
                    let number =
                        psio::from_pssz::<u64>(&envelope.body).map_err(|e| anyhow!("{e}"))?;
                    events.borrow_mut().push(number);
                    if events.borrow().len() as u64 == *most {
                        over.notify_one();
                    }
                }
                _ => return Ok(vec![]),
            }
            let came = events.borrow().len() as u64;
            if came >= *most {
                return Ok(vec![]);
            }
            Ok(vec![Envelope {
                instance: envelope.instance,
                request: came + 1,
                to: PAIR.to_string(),
                method: "read".to_string(),
                ..Envelope::default()
            }])
        }
    }

    /// ONE BURST OF A PAIR THAT GOES ROUND IS THE BROKER'S MOST OF A PASS
    /// IN TURNS, AND IT SAYS THAT WORK IS LEFT. The figure is the
    /// broker's, by its name: psicl has none of its own.
    ///
    /// FAULTS CAUGHT: the count left out of the burst (it carries until
    /// the pair's own end, and then says no work is left); a figure of
    /// psicl's own in the broker's place (half of it).
    #[tokio::test]
    async fn a_burst_of_a_pair_that_goes_round_is_the_brokers_most_of_a_pass_and_leaves_work() {
        let (mut driver, _plugin, _home) = a_driver("pair-burst", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let pair = Pair::goes_round(&mut driver, 1, 8 * BURST);
        // (The first burst begins with the modules' start.)
        driver.settle();
        let before = pair.rounds();
        assert!(
            driver.settle(),
            "a burst of a pair that goes round says that no work is left"
        );
        assert_eq!(pair.rounds() - before, BURST);
    }

    /// A STEP WHOSE FIRST BURST LEFT WORK CARRIES THAT BURST ALONE, AND
    /// SAYS THAT WORK IS LEFT. The next step's first burst goes on from
    /// there, and whoever steps the driver has come round in between.
    ///
    /// FAULTS CAUGHT: a second burst carried in such a step (the pair
    /// goes round twice the figure in it); the step saying only whether
    /// it handled something (`false` here, which its caller takes for
    /// nothing having happened).
    #[tokio::test]
    async fn a_step_whose_first_burst_left_work_carries_that_burst_alone_and_says_so() {
        let (mut driver, _plugin, _home) = a_driver("pair-step", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let pair = Pair::goes_round(&mut driver, 1, 8 * BURST);
        // (The first burst begins with the modules' start.)
        driver.settle();
        let before = pair.rounds();
        let left = driver.step(Duration::ZERO).await;
        assert_eq!((left, pair.rounds() - before), (true, BURST));
    }

    /// A PAIR THAT GOES ROUND ENDS WHERE ITS VIEW IS STARTED AGAIN: what
    /// the view that ran asked and sent is dropped with it
    /// (`Views::start`), and the plugin is asked nothing more. (A terminal
    /// has no other close of one view: a view that is left for another
    /// stays open behind it.)
    ///
    /// FAULT CAUGHT: the new start left out where a view runs there.
    #[tokio::test]
    async fn a_pair_that_goes_round_ends_where_its_view_is_started_again() {
        let (mut driver, _plugin, _home) = a_driver("pair-again", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        Pair::goes_round(&mut driver, 1, 8 * BURST);
        driver.settle();
        // (The app's view on that terminal anew: one that reads nothing.)
        driver.open_view(1, PAIR, Box::new(Fake::default()));
        assert!(
            !driver.settle(),
            "the pair goes on though its view was started again"
        );
    }

    /// A PAIR THAT GOES ROUND ENDS WHEN ITS TERMINAL LEAVES: the
    /// terminal's views are over with it ([`Driver::detach`]).
    ///
    /// FAULT CAUGHT: the terminal's views not ended where it detaches.
    #[tokio::test]
    async fn a_pair_that_goes_round_ends_when_its_terminal_leaves() {
        let (mut driver, _plugin, _home) = a_driver("pair-left", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        Pair::goes_round(&mut driver, 1, 8 * BURST);
        driver.settle();
        driver.detach(1);
        assert!(
            !driver.settle(),
            "the pair goes on though its terminal left"
        );
    }

    /// AN EVENT THAT IS NO `notice` IS KEPT FOR NO TERMINAL, however long
    /// a pair keeps itself going and though the terminal takes nothing
    /// meanwhile. A terminal reads one thing of the plugins' events: an
    /// app's `notice`, for its notice line (`tui::App::settle`). This
    /// pair's plugin says an event of another name at each of its turns,
    /// sixteen bursts of them: the terminal is kept none, at no step.
    /// (What was kept here before grew by a burst's events at each step
    /// and was the terminal's to empty; nothing grows now, so this case
    /// no longer sees the count of a burst: that is
    /// `a_step_whose_first_burst_left_work_carries_that_burst_alone_and_says_so`'s.)
    ///
    /// FAULT CAUGHT: every event kept for every terminal, whatever its
    /// name.
    #[tokio::test]
    async fn a_terminal_is_kept_nothing_of_a_pair_whose_events_are_no_notices() {
        let (mut driver, _plugin, _home) = a_driver("pair-heard", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let pair = Pair::goes_round(&mut driver, 1, 16 * BURST);
        let mut most_kept = 0;
        for _ in 0..64 {
            if pair.rounds() == pair.most {
                break;
            }
            driver.step(Duration::ZERO).await;
            most_kept = most_kept.max(driver.terminals[&1].heard.len());
        }
        let whole = pair.events.borrow().len() as u64 == pair.most;
        assert_eq!((whole, most_kept), (true, 0));
    }

    /// A CHAIN LONGER THAN A BURST ARRIVES WHOLE AND IN ORDER, AND THE
    /// DRIVER IS AT REST AFTER IT. The driver is stepped as a loop steps
    /// it, with no limit, again and again: where a burst left work the
    /// step waits for nothing, so the chain goes on with nothing from
    /// outside; nothing of it is cut, refused or handed over out of its
    /// turn; and when it is over the step waits, and nothing wakes the
    /// loop. (The chain: a pair whose own end comes in its fourth burst.)
    ///
    /// FAULTS CAUGHT: the step's wait kept where its burst left work (the
    /// chain stops after its first burst: nothing comes that ends the
    /// wait); the step giving the thread up where no work is left (the
    /// loop turns without end).
    #[tokio::test]
    async fn a_chain_longer_than_a_burst_arrives_whole_and_in_order_and_the_driver_rests_after_it()
    {
        let (mut driver, _plugin, _home) = a_driver("pair-chain", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let most = 3 * BURST + 7;
        let pair = Pair::goes_round(&mut driver, 1, most);
        let (stepped, polls) = Polled::of(async move {
            loop {
                driver.step(NO_LIMIT).await;
            }
        });
        let outside = async {
            let _stepped = tokio::task::spawn_local(stepped);
            let whole = tokio::time::timeout(Duration::from_secs(20), pair.ended()).await;
            let came = pair.events.borrow().clone();
            assert!(
                whole.is_ok() && came == (1..=most).collect::<Vec<u64>>(),
                "{} of {most} events came (the last: {:?})",
                came.len(),
                came.last()
            );
            assert!(
                at_rest(&polls).await,
                "the driver's loop turns with no work left"
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// What `doing` comes to AT ITS FIRST POLL; none: it waits for
    /// something there. (No clock is read and no time passes: whether a
    /// step waits is seen from what one poll of it answers.)
    pub(crate) async fn at_its_first_poll<F: std::future::Future>(doing: F) -> Option<F::Output> {
        let mut doing = std::pin::pin!(doing);
        std::future::poll_fn(|cx| {
            std::task::Poll::Ready(match doing.as_mut().poll(cx) {
                std::task::Poll::Ready(came) => Some(came),
                std::task::Poll::Pending => None,
            })
        })
        .await
    }

    /// A STEP WHOSE FIRST BURST CARRIED A CHAIN TO ITS END WAITS FOR
    /// NOTHING, AND SAYS SO. The chain is a burst and a little long. One
    /// burst is carried as a terminal's turn carries it, and leaves work;
    /// then the driver is stepped ONCE, with no limit. That step's own
    /// first burst carries the rest and leaves none: nothing comes after
    /// it that ends a wait, and what it brought is the stepper's to look
    /// at. The step is over at its first poll, and says `true`.
    ///
    /// FAULTS CAUGHT: the step waiting wherever its first burst left no
    /// work (it is not over at its first poll); the count left out of
    /// the burst (the one before the step leaves no work).
    #[tokio::test]
    async fn a_step_whose_first_burst_carried_a_chain_to_its_end_waits_for_nothing() {
        let (mut driver, _plugin, _home) = a_driver("chain-end", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let most = BURST + 7;
        let pair = Pair::goes_round(&mut driver, 1, most);
        assert!(
            driver.settle(),
            "a burst of a chain longer than it says that no work is left"
        );
        let stepped = at_its_first_poll(driver.step(NO_LIMIT)).await;
        assert_eq!((stepped, pair.rounds()), (Some(true), most));
    }

    /// A STEP WHOSE FIRST BURST ONLY CARRIED WHAT WAITED IN THE BROKER
    /// WAITS FOR NOTHING EITHER, AND TELLS THE TIME. The plugin is handed
    /// something between two bursts (the host pokes it) and says an event
    /// to whoever listens outside the modules; no burst follows before
    /// the step. The step's first turn carries the event out and hands
    /// the host no call: nothing moved here, and the burst has still
    /// brought something. The step is over at its first poll, and says
    /// `true`. AND A REQUEST FROM OUTSIDE WHOSE TIME CAME IS ENDED IN
    /// THAT STEP, in the broker's words: a step that waits for nothing
    /// tells the broker the time as every other does.
    ///
    /// FAULTS CAUGHT: the broker not asked whether it has something to
    /// carry (the burst says it carried nothing, and the step waits); the
    /// time not told in a step whose burst carried something and left no
    /// work (the request is not ended in it).
    #[tokio::test]
    async fn a_step_whose_first_burst_only_carried_what_waited_in_the_broker_waits_for_nothing() {
        use psibase_broker::broker::REQUEST_TIMEOUT_MS;
        let (mut driver, plugin, _home) = a_driver("queued", false);
        driver.broker.listen("shop");
        // (A request from outside, which the plugin does not answer.)
        let asked = driver.broker.request_as(
            &psibase_client_plugin::envelope::view_address("shop"),
            "shop",
            "buy",
            vec![],
        );
        driver.settle();
        driver.ahead_ms += REQUEST_TIMEOUT_MS + 1;
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            to: VIEWS.to_string(),
            method: "changed".to_string(),
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        let stepped = at_its_first_poll(driver.step(NO_LIMIT)).await;
        let came: Vec<(Option<u64>, String)> = driver
            .broker
            .take_outside()
            .into_iter()
            .map(|message| (message.in_reply_to, message.method))
            .collect();
        assert_eq!(
            (stepped, came),
            (
                Some(true),
                vec![
                    (None, "changed".to_string()),
                    (Some(asked), ERROR.to_string())
                ]
            )
        );
    }

    /// `seat`'s view asks its plugin something (the view's number 7);
    /// the plugin's number for that request.
    pub(crate) fn the_view_asks(
        driver: &mut Driver,
        plugin: &Fake,
        view: &Fake,
        seat: SeatId,
    ) -> u64 {
        a_view_asks(driver, plugin, view, seat, "shop", 7)
    }

    /// `seat`'s view of `app` asks its plugin something, as the view's
    /// number `local`; the plugin's number for that request.
    fn a_view_asks(
        driver: &mut Driver,
        plugin: &Fake,
        view: &Fake,
        seat: SeatId,
        app: &str,
        local: u64,
    ) -> u64 {
        view.will_send(app, local, "buy", b"");
        driver.tell_view(seat, app, "poke", vec![]);
        driver.settle();
        plugin.got().last().unwrap().request
    }

    /// The plugin asks the user a question while it serves `serving`
    /// (None: of its own accord), as its request `number`.
    fn the_plugin_asks(driver: &mut Driver, plugin: &Fake, serving: Option<u64>, number: u64) {
        let question = host::Question {
            title: "Really?".to_string(),
            text: "buy it".to_string(),
            choices: vec!["Yes".to_string(), "No".to_string()],
        };
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: HOST.to_string(),
            method: "ask".to_string(),
            body: psio::to_pssz(&(question,)),
            on_behalf_of: serving,
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
    }

    #[track_caller]
    fn refusal(plugin: &Fake, number: u64) -> String {
        let replies = plugin.replies(number);
        assert_eq!(replies.len(), 1, "answered once");
        assert_eq!(replies[0].0, ERROR);
        psio::from_pssz::<String>(&replies[0].1).unwrap()
    }

    /// The sign-in screen's question to the node is for an account's name,
    /// as `psicl login` is: tkbznonku's number's text is refused, and
    /// neither the vault nor the node is asked.
    #[tokio::test]
    async fn the_trial_sign_in_is_for_an_accounts_name_and_not_for_a_numbers_text() {
        let (mut driver, _plugin, _home) = a_driver("trial-name", false);
        let refused = driver
            .try_sign_in("#lahl5g6q6hxia", "k1")
            .await
            .unwrap_err();
        assert_eq!(
            format!("{refused:#}"),
            "`#lahl5g6q6hxia` is not an account name"
        );
    }

    #[test]
    fn a_question_is_asked_of_the_terminal_whose_view_asked_and_answered_only_there() {
        let (mut driver, plugin, _one, two, _home) = two_terminals("asked");
        let serving = the_view_asks(&mut driver, &plugin, &two, 2);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 31);
        assert!(
            driver.question(1).is_none(),
            "the other terminal is asked nothing"
        );
        assert_eq!(
            driver.question(2).map(|q| q.title.as_str()),
            Some("Really?")
        );
        // What the other terminal's person presses answers nothing.
        driver.answer(1, Answer::Choice(0));
        assert!(driver.question(2).is_some() && plugin.replies(31).is_empty());
        driver.answer(2, Answer::Choice(1));
        assert_eq!(plugin.replies(31), [(OK.to_string(), psio::to_pssz(&1u32))]);
        assert!(driver.question(2).is_none());
    }

    #[test]
    fn what_no_terminals_view_asked_for_is_refused_and_put_before_nobody() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("nobody");
        // The plugin of its own accord (an event, a timer): two terminals are attached, and neither is asked.
        the_plugin_asks(&mut driver, &plugin, None, 41);
        assert!(driver.question(1).is_none() && driver.question(2).is_none());
        let why = refusal(&plugin, 41);
        assert!(
            as_error(why.clone()).is_no_terminal() && why.contains("nobody is here"),
            "{why}"
        );
    }

    #[test]
    fn a_view_no_terminals_view_asked_for_is_brought_to_nobodys_front() {
        // A broker process, both terminals with a screen. The plugin of its own accord has its view presented:
        // neither terminal is shown it, and the plugin is told that no view can be shown.
        let (mut driver, plugin, one, _two, _home) = two_terminals("present-nobody");
        driver.terminal(1).can_present = true;
        driver.terminal(2).can_present = true;
        let shown = |driver: &Driver| [1, 2].map(|seat| driver.term(seat).presentations.len());
        the_plugin_presents(&mut driver, &plugin, None, "r1", 41);
        assert_eq!(
            (shown(&driver), answered(&plugin, 41)),
            ([0, 0], not_shown("r1"))
        );
        // The same inside terminal 1's view's open request: shown there, and on no other.
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_presents(&mut driver, &plugin, Some(serving), "r2", 42);
        assert_eq!(
            (shown(&driver), answered(&plugin, 42)),
            ([1, 0], vec!["ok: []".to_string()])
        );
    }

    // -----------------------------------------------------------------
    // The most presentations an app has queued at a terminal

    /// THE FIGURE, written here and not read from the client: a case that
    /// read the client's own would hold for any figure.
    pub(crate) const QUEUED_MOST: u64 = 64;

    /// The presentations queued for `seat`, in their order: each one's
    /// app and request.
    pub(crate) fn queued_at(driver: &Driver, seat: SeatId) -> Vec<String> {
        let queued = driver.term(seat).presentations.iter();
        queued
            .map(|queued| format!("{} {}", queued.app, queued.request))
            .collect()
    }

    /// What is kept for `seat` of its requests: how many it holds
    /// ([`Terminal::taken`]), and how many ends wait for it.
    pub(crate) fn kept_at(driver: &Driver, seat: SeatId) -> (usize, usize) {
        let terminal = driver.term(seat);
        (terminal.taken.len(), terminal.dismissed.len())
    }

    /// A DECISION IS ASKED FOR, AS AN APP WITH A VIEW DOES IT: `seat`'s
    /// view of `app` asks its plugin for something (the view's request
    /// `number`), and the plugin has the app's view presented for the
    /// decision `request` (its call `number` to the host) and refuses the
    /// asking as the person's to decide first ([`decide_in`]). The broker
    /// keeps such an asking while the presentation is open.
    pub(crate) fn a_decision_is_asked_for(
        driver: &mut Driver,
        plugin: &Fake,
        view: &Fake,
        seat: SeatId,
        app: &str,
        request: &str,
        number: u64,
    ) {
        let serving = a_view_asks(driver, plugin, view, seat, app, number);
        a_plugin_needs_a_decision(driver, plugin, app, serving, request, number);
    }

    /// What a plugin is answered whose presentation is queued.
    pub(crate) fn is_queued() -> Vec<String> {
        vec!["ok: []".to_string()]
    }

    /// ONE MORE PRESENTATION THAN AN APP MAY HAVE QUEUED AT A TERMINAL IS
    /// REFUSED AND ENDED UNDECIDED, AND THOSE THAT ARE QUEUED STAY. Shop's
    /// view at terminal 1 asks 65 times, and each time shop's plugin has
    /// the view presented for a decision of another name and refuses the
    /// asking as the person's to decide first. The first 64 are queued,
    /// in their order, and the plugin is told so of each. The 65th is
    /// not queued: the plugin is refused in the words it hears where no
    /// view can be shown, and the asking that waited for it is answered
    /// with the plugin's own refusal as it was. The askings of the 64
    /// wait on.
    ///
    /// FAULTS CAUGHT: no most (65 are queued); the oldest pushed out for
    /// the one more; the one more dropped and its plugin told that it is
    /// queued; the one more refused and not ended (its asking waits for a
    /// view that is never shown).
    #[test]
    fn one_more_presentation_than_an_app_may_have_queued_at_a_terminal_is_ended_undecided() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("queued-most");
        driver.terminal(1).can_present = true;
        for number in 1..=QUEUED_MOST + 1 {
            let request = format!("r{number}");
            a_decision_is_asked_for(&mut driver, &plugin, &one, 1, "shop", &request, number);
        }
        // THE 64 STAY, in their order.
        let stay = (1..=QUEUED_MOST).map(|number| format!("shop r{number}"));
        assert_eq!(queued_at(&driver, 1), stay.collect::<Vec<_>>());
        // THE PLUGIN IS TOLD: each of the 64 is queued, and the one more is not shown.
        let told = (1..=QUEUED_MOST).all(|number| answered(&plugin, number) == is_queued());
        let one_more = format!("r{}", QUEUED_MOST + 1);
        assert_eq!(
            (told, answered(&plugin, QUEUED_MOST + 1)),
            (true, not_shown(&one_more))
        );
        // ITS ASKING IS ANSWERED with the plugin's refusal as it was; the others wait.
        let wait = (1..=QUEUED_MOST).all(|number| failures_of(&one, number).is_empty());
        assert_eq!(
            (wait, failures_of(&one, QUEUED_MOST + 1)),
            (true, vec![decide_in("shop", &one_more)])
        );
    }

    /// AN APP AT ITS MOST AT ONE TERMINAL SHUTS OUT NEITHER ANOTHER APP
    /// THERE NOR ITSELF AT ANOTHER TERMINAL. Shop has 64 presentations
    /// queued at terminal 1. Mall's view there asks, and mall's first is
    /// queued behind them: it comes up in its turn. Shop's view at
    /// terminal 2 asks, and shop's first there is queued there. And one
    /// more of shop's at terminal 1 is not queued.
    ///
    /// FAULTS CAUGHT: a most for the terminal, whichever app queued (with
    /// one app at it, another app's is refused there); a most for the
    /// app, whichever terminal (at it at one terminal, the app's is
    /// refused at another).
    #[test]
    fn an_app_at_its_most_at_a_terminal_shuts_out_no_other_app_there_and_not_itself_elsewhere() {
        let (mut driver, shop, one, two, _home) = two_terminals("queued-most-others");
        driver.terminal(1).can_present = true;
        driver.terminal(2).can_present = true;
        let (mall, malls) = (a_mall(&mut driver), Fake::default());
        driver.open_view(1, "mall", Box::new(malls.clone()));
        driver.settle();
        for number in 1..=QUEUED_MOST {
            let request = format!("r{number}");
            a_decision_is_asked_for(&mut driver, &shop, &one, 1, "shop", &request, number);
        }
        let (there, again) = (QUEUED_MOST + 1, QUEUED_MOST + 2);
        a_decision_is_asked_for(&mut driver, &mall, &malls, 1, "mall", "m1", 1);
        a_decision_is_asked_for(&mut driver, &shop, &two, 2, "shop", "t1", there);
        a_decision_is_asked_for(&mut driver, &shop, &one, 1, "shop", "r65", again);
        // ANOTHER APP'S FIRST is queued behind the 64, and nothing more of shop's is.
        let stay = (1..=QUEUED_MOST).map(|number| format!("shop r{number}"));
        let stay: Vec<String> = stay.chain(["mall m1".to_string()]).collect();
        assert_eq!(
            (queued_at(&driver, 1), answered(&mall, 1)),
            (stay, is_queued())
        );
        // THE APP'S OWN FIRST AT ANOTHER TERMINAL is queued there.
        assert_eq!(
            (queued_at(&driver, 2), answered(&shop, there)),
            (vec!["shop t1".to_string()], is_queued())
        );
    }

    /// A REQUEST PRESENTED AGAIN WHILE IT IS QUEUED IS QUEUED ONCE, AND
    /// AT ITS APP'S MOST IT STAYS AS IT IS. Shop's view asks twice for
    /// the decision `r1`: it is queued once, the plugin is told both
    /// times that it is queued, and both askings wait for it. With 64 of
    /// shop's queued the view asks for `r1` a third time: nothing is
    /// refused and nothing is ended, and the three askings wait. (One
    /// record in the broker stands for a request's presentation, however
    /// many askings wait for it: a refusal of the third would end it for
    /// the two that are queued.)
    ///
    /// FAULTS CAUGHT: a request queued as often as it is presented; the
    /// app's most asked before whether the request is queued already (at
    /// the most the third is refused, and the three askings are answered
    /// with the plugin's refusal though the request is still queued).
    #[test]
    fn a_request_presented_again_while_it_is_queued_is_queued_once_and_stays_at_its_apps_most() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("queued-once");
        driver.terminal(1).can_present = true;
        let again = |driver: &mut Driver, number: u64| {
            a_decision_is_asked_for(driver, &plugin, &one, 1, "shop", "r1", number);
        };
        again(&mut driver, 1);
        again(&mut driver, 2);
        assert_eq!(
            (queued_at(&driver, 1), answered(&plugin, 2)),
            (vec!["shop r1".to_string()], is_queued())
        );
        // SHOP IS AT ITS MOST, and `r1` is presented once more.
        for number in 2..=QUEUED_MOST {
            let request = format!("r{number}");
            a_decision_is_asked_for(&mut driver, &plugin, &one, 1, "shop", &request, number + 1);
        }
        let third = QUEUED_MOST + 2;
        again(&mut driver, third);
        let stay = (1..=QUEUED_MOST).map(|number| format!("shop r{number}"));
        let answers = [1, 2, third].map(|asking| failures_of(&one, asking));
        assert_eq!(
            (queued_at(&driver, 1), answered(&plugin, third), answers),
            (stay.collect::<Vec<_>>(), is_queued(), Default::default())
        );
    }

    /// WHAT A PLUGIN ENDS IS KEPT FOR NO TERMINAL THAT SHOWS NO VIEW. Two
    /// terminals are attached, and neither shows views for a decision
    /// (as a command's does not). Shop's plugin says of twenty requests
    /// that the decision is made, and presents each for nobody. Neither
    /// terminal is told of an end, and neither holds a request: it has
    /// no turn that would take one.
    ///
    /// FAULT CAUGHT: every terminal told of every end a plugin says (its
    /// list grows for as long as it is attached).
    #[test]
    fn what_a_plugin_ends_is_kept_for_no_terminal_that_shows_no_view() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("ended-no-screen");
        for number in 1..=20u64 {
            let request = format!("n{number}");
            let said = (request.clone(),);
            asks_host(
                &mut driver,
                &plugin,
                "shop",
                None,
                2 * number,
                "dismiss",
                &said,
            );
            the_plugin_presents(&mut driver, &plugin, None, &request, 2 * number + 1);
        }
        let kept = [1, 2].map(|seat| kept_at(&driver, seat));
        assert_eq!(kept, [(0, 0), (0, 0)]);
    }

    // -----------------------------------------------------------------
    // The most questions an app has waiting at a terminal

    /// THE FIGURE, written here and not read from the client: a case that
    /// read the client's own would hold for any figure.
    const ASKED_MOST: u64 = 64;

    /// What a call is refused with where its question is one more than
    /// its app may have waiting at the terminal: the kind, and the one
    /// sentence, which names the app as a person reads it.
    fn too_many_from(app: &str) -> String {
        format!("host: too many questions from {app} are waiting to be answered here; this one was not asked")
    }

    /// `app`'s plugin asks the person the question `title` while it
    /// serves `serving`, as its request `number`.
    fn a_plugin_asks(
        driver: &mut Driver,
        plugin: &Fake,
        app: &str,
        serving: u64,
        number: u64,
        title: &str,
    ) {
        let question = host::Question {
            title: title.to_string(),
            text: "buy it".to_string(),
            choices: vec!["Yes".to_string(), "No".to_string()],
        };
        let serving = Some(serving);
        asks_host(driver, plugin, app, serving, number, "ask", &(question,));
    }

    /// `app`'s plugin asks its most of questions while it serves
    /// `serving`: `q1` to `q64`, as its requests 101 to 164.
    fn asks_its_most(driver: &mut Driver, plugin: &Fake, app: &str, serving: u64) {
        for number in 1..=ASKED_MOST {
            let title = format!("q{number}");
            a_plugin_asks(driver, plugin, app, serving, 100 + number, &title);
        }
    }

    /// The questions that wait at `seat`, the open one first: each one's
    /// title.
    fn asked_at(driver: &Driver, seat: SeatId) -> Vec<String> {
        let waiting = driver.term(seat).questions.iter();
        waiting.map(|question| question.title.clone()).collect()
    }

    /// The titles `q<from>` to `q<to>`, in their order.
    fn titles(from: u64, to: u64) -> Vec<String> {
        (from..=to).map(|number| format!("q{number}")).collect()
    }

    /// ONE QUESTION MORE THAN AN APP MAY HAVE WAITING AT A TERMINAL IS NOT
    /// ASKED, AND THE 64 STAY AS THEY ARE. Shop's plugin asks 65 questions
    /// while it serves one request of terminal 1's view (a module's one
    /// delivery is bounded in its bytes and not in how many calls it
    /// makes). THE 65TH CALL IS REFUSED, as the host's own: in the one
    /// sentence, which names the app, and the question's title after it.
    /// It is not the refusal of nobody being there (a terminal is there),
    /// and not the person's no (nobody was asked). THE 64 WAIT IN THEIR
    /// ORDER, and none of their calls is answered.
    ///
    /// FAULTS CAUGHT: no most (the 65th is asked too); the oldest pushed
    /// out for the newest; the refusal said as nobody's; said as the
    /// person's no; the title left out.
    #[test]
    fn one_more_question_than_an_app_may_have_waiting_at_a_terminal_is_not_asked() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("asked-most");
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        a_plugin_asks(&mut driver, &plugin, "shop", serving, 165, "q65");
        let wait = (101..=164).all(|number| plugin.replies(number).is_empty());
        let why = refusal(&plugin, 165);
        let refused = as_error(why.clone());
        assert_eq!(
            (asked_at(&driver, 1), wait, why, refused.is_no_terminal()),
            (
                titles(1, 64),
                true,
                format!("{}: q65", too_many_from("shop")),
                false
            )
        );
    }

    /// AN APP AT ITS MOST OF QUESTIONS AT ONE TERMINAL SHUTS OUT NEITHER
    /// ANOTHER APP THERE NOR ITSELF AT ANOTHER TERMINAL, AND THE SENTENCE
    /// NAMES THE APP AS THE TERMINAL NAMES IT. Shop has its 64 waiting at
    /// terminal 1. The plugin of `profiles` (a person reads "Profile")
    /// asks while it serves terminal 1's view of it: asked there, behind
    /// shop's. Shop's plugin asks for terminal 2's view: asked there.
    /// Then `profiles` asks until it has its own 64 at terminal 1, and
    /// once more: that one is refused, and the sentence says "Profile".
    ///
    /// FAULTS CAUGHT: a most for the terminal, whichever app asks (with
    /// one app at it, another app's question is refused there); a most
    /// for the app, whichever terminal; the app named by its account.
    #[test]
    fn an_app_at_its_most_of_questions_shuts_out_no_other_app_there_and_not_itself_elsewhere() {
        let (mut driver, shop, one, two, _home) = two_terminals("asked-most-others");
        let (profile, profiles) = (Fake::default(), Fake::default());
        assert!(driver
            .broker
            .add_plugin("profiles", Box::new(profile.clone())));
        driver.open_view(1, "profiles", Box::new(profiles.clone()));
        driver.settle();
        let here = the_view_asks(&mut driver, &shop, &one, 1);
        asks_its_most(&mut driver, &shop, "shop", here);
        // ANOTHER APP'S FIRST there, and the app's own first at another terminal.
        let other = a_view_asks(&mut driver, &profile, &profiles, 1, "profiles", 8);
        a_plugin_asks(&mut driver, &profile, "profiles", other, 201, "p1");
        let there = the_view_asks(&mut driver, &shop, &two, 2);
        a_plugin_asks(&mut driver, &shop, "shop", there, 300, "t1");
        let mut behind = titles(1, 64);
        behind.push("p1".to_string());
        assert_eq!(
            (asked_at(&driver, 1), asked_at(&driver, 2)),
            (behind, vec!["t1".to_string()])
        );
        // THE OTHER APP AT ITS OWN MOST there: its one more is refused, by its name.
        for number in 2..=ASKED_MOST + 1 {
            let title = format!("p{number}");
            a_plugin_asks(
                &mut driver,
                &profile,
                "profiles",
                other,
                200 + number,
                &title,
            );
        }
        assert_eq!(
            (asked_at(&driver, 1).len(), refusal(&profile, 265)),
            (128, format!("{}: p65", too_many_from("Profile")))
        );
    }

    /// IT IS A COUNT OF WHAT WAITS NOW: A QUESTION THAT IS ANSWERED MAKES
    /// ROOM FOR ONE MORE. Shop has its 64 waiting at terminal 1. The
    /// person answers the open one (`q1`), and shop's plugin asks again:
    /// that question is asked, the last of 64.
    ///
    /// FAULT CAUGHT: a count of all the app ever asked there.
    #[test]
    fn a_question_that_is_answered_makes_room_for_one_more_of_its_app() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("asked-most-room");
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        driver.answer(1, Answer::Choice(0));
        a_plugin_asks(&mut driver, &plugin, "shop", serving, 165, "q65");
        assert_eq!(
            (asked_at(&driver, 1), plugin.replies(165)),
            (titles(2, 65), Vec::new())
        );
    }

    /// What is left of a transaction, and what waits at terminal 1: how
    /// often the node was asked for a head to sign against, how many
    /// transactions wait for a word, a key or the head, how many are open
    /// in the broker, and how many questions wait at the terminal.
    fn left_of_it(driver: &Driver) -> (u64, usize, usize, usize) {
        (
            driver.heads_asked,
            driver.waiting.len(),
            driver.broker.open_transactions(),
            asked_at(driver, 1).len(),
        )
    }

    /// A TRANSACTION WHOSE "SIGN THIS TRANSACTION?" IS THE QUESTION THAT
    /// IS NOT ASKED IS NOT SIGNED, AND NOTHING IS SENT. Mall's view at
    /// terminal 1 asks mall's plugin, which asks shop's; shop's plugin has
    /// its 64 questions waiting there and submits a transaction, which
    /// crosses apps: the person would be asked to sign it. THE SUBMIT IS
    /// REFUSED in the one sentence, and NOTHING IS LEFT OF THE
    /// TRANSACTION: the node was not asked for a head, none waits for a
    /// word or a key, none is open in the broker; the 64 questions wait
    /// as before. (The key is open: a transaction that was approved here
    /// would go to the head.)
    ///
    /// FAULTS CAUGHT: the transaction kept where its question is not
    /// asked; the transaction taken as approved where nobody is asked.
    #[tokio::test]
    async fn a_transaction_whose_sign_question_is_not_asked_is_not_signed_and_nothing_is_sent() {
        let (mut driver, plugin, _one, _two, home) = two_terminals("asked-most-sign");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let serving = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 11);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        the_plugin_submits(&mut driver, &plugin, serving, 51);
        let end = Instant::now() + Duration::from_secs(60);
        let open = |driver: &Driver, plugin: &Fake| {
            plugin.replies(51).is_empty() && asked_at(driver, 1).len() == 64
        };
        while open(&driver, &plugin) && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(
            (refusal(&plugin, 51), left_of_it(&driver)),
            (too_many_from("shop"), (0, 0, 0, 64))
        );
    }

    /// THE SAME FOR THE PASSPHRASE OF ITS KEY, the other question a
    /// transaction leads to. Shop's own view asks shop's plugin, which
    /// has its 64 questions waiting at terminal 1 and submits an action
    /// of its own service: nobody is asked whether to sign that, and the
    /// key is locked, so the person would be asked its passphrase. THE
    /// SUBMIT IS REFUSED in the one sentence, nothing is left of the
    /// transaction, and the key is locked as before.
    ///
    /// FAULT CAUGHT: the transaction kept where the passphrase is not
    /// asked for.
    #[tokio::test]
    async fn a_transaction_whose_passphrase_question_is_not_asked_is_not_signed_and_nothing_is_sent(
    ) {
        let (mut driver, plugin, one, _two, home) = two_terminals("asked-most-passphrase");
        driver.broker.set_fuel_app("");
        has_a_locked_key(&mut driver, &home);
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        the_plugin_submits(&mut driver, &plugin, serving, 51);
        let locked = !driver.vault.is_unlocked(&driver.user);
        assert_eq!(
            (refusal(&plugin, 51), left_of_it(&driver), locked),
            (too_many_from("shop"), (0, 0, 0, 64), true)
        );
    }

    /// A QUESTION ABOUT A HOST OUTSIDE THE NETWORK COUNTS FOR THE APP
    /// WHOSE PLUGIN ASKS TO CONTACT IT, and the sentence names that app.
    /// Mall's view at terminal 1 asks mall's plugin, which asks shop's.
    /// Shop's plugin has its 64 questions waiting there and asks to
    /// contact a host that is not on the person's list: the question
    /// would be "Allow mall, through shop, to contact example.com?". It
    /// is one more of SHOP's (mall has none waiting): the call is
    /// refused in the one sentence, with that title after it, and the 64
    /// wait as before.
    ///
    /// FAULT CAUGHT: the question counted for the app whose view began
    /// it (mall, which has none waiting: it is asked).
    #[test]
    fn a_question_about_an_outside_host_counts_for_the_app_whose_plugin_asks() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("asked-most-outside");
        let mall = a_mall(&mut driver);
        let serving = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 11);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        let request = host::OutsideRequest {
            method: "GET".into(),
            path: "/".into(),
            content_type: String::new(),
            body: vec![],
        };
        let contact = ("example.com".to_string(), request);
        let serving = Some(serving);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            165,
            "outside",
            &contact,
        );
        let title = "Allow mall, through shop, to contact example.com?";
        assert_eq!(
            (refusal(&plugin, 165), asked_at(&driver, 1).len()),
            (format!("{}: {title}", too_many_from("shop")), 64)
        );
    }

    /// THE OTHER QUESTIONS OF AN APP AT ITS MOST ARE REFUSED IN THE ONE
    /// SENTENCE ALONE: the chooser of files (which file, and where to
    /// keep one), and whether the app may send transactions with nobody
    /// asked (`host.background_ask`). Shop's own view at terminal 1 asks
    /// shop's plugin, which has its 64 questions waiting there and asks
    /// each of the three: each call is refused so, none as nobody's, and
    /// the 64 wait as before.
    ///
    /// FAULTS CAUGHT: no most; the refusal said as nobody's.
    #[test]
    fn the_other_questions_of_an_app_at_its_most_are_refused_in_the_one_sentence_alone() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("asked-most-kinds");
        driver.terminal(1).can_present = true;
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        asks_its_most(&mut driver, &plugin, "shop", serving);
        let serving = Some(serving);
        let (pick, save, send) = ((options(true),), ("x".to_string(),), (REASON.to_string(),));
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            165,
            "pick_files",
            &pick,
        );
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            166,
            "save_file",
            &save,
        );
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            167,
            "background_ask",
            &send,
        );
        let refused = [165, 166, 167].map(|number| refusal(&plugin, number));
        let nobodys = refused.clone().map(|why| as_error(why).is_no_terminal());
        assert_eq!(
            (refused, nobodys, asked_at(&driver, 1).len()),
            ([(); 3].map(|_| too_many_from("shop")), [false; 3], 64)
        );
    }

    /// ONE QUESTION MORE THAN THE BRIDGE MAY HAVE WAITING AT A TERMINAL,
    /// OF THOSE THE CLIENT ASKS BEFORE IT FINISHES A TRANSFER ON ANOTHER
    /// NETWORK, IS NOT ASKED, AND ITS CARRY IS TOLD THAT NOBODY SAID YES.
    /// Sixty-five carries each have the person at terminal 1 asked. The
    /// first 64 questions wait, unanswered; the 65th carry has its answer
    /// at once, and it is no.
    ///
    /// FAULTS CAUGHT: no most; the carry told yes where nobody was asked.
    #[test]
    fn one_more_question_of_the_bridges_carries_than_may_wait_is_answered_no() {
        let (mut driver, _plugin, _one, _two, _home) = two_terminals("asked-most-carry");
        let mut answers = Vec::new();
        for number in 1..=ASKED_MOST + 1 {
            let (answer, answered) = std::sync::mpsc::channel();
            let lines = vec![format!("c{number}"), "as your account there?".to_string()];
            let seat = 1;
            crate::across::event(
                &mut driver,
                crate::across::Event::Ask {
                    seat,
                    lines,
                    answer,
                },
            );
            answers.push(answered);
        }
        let said: Vec<Option<bool>> = answers.iter().map(|said| said.try_recv().ok()).collect();
        let mut expected = vec![None; 64];
        expected.push(Some(false));
        assert_eq!((said, asked_at(&driver, 1).len()), (expected, 64));
    }

    /// What a module makes of a refusal.
    fn as_error(text: String) -> psibase_client_plugin::Error {
        psibase_client_plugin::Error::new(text)
    }

    #[test]
    fn nobody_to_ask_is_the_hosts_own_refusal_and_never_the_users_no() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("own-refusal");
        // Nobody's question: the host's own refusal, of the kind
        // `needs-user`, marked `no-terminal`; it names no app's view to
        // decide in (that is the other `needs-user`).
        the_plugin_asks(&mut driver, &plugin, None, 41);
        let nobody = as_error(refusal(&plugin, 41));
        assert_eq!(nobody.kind(), kind::NEEDS_USER);
        assert!(
            nobody.is_no_terminal() && nobody.needed().is_none(),
            "{}",
            nobody.text()
        );
        assert_eq!(
            nobody.to_string(),
            no_terminal("nobody is here to be asked: Really?")
        );
        // The user's own no, at a terminal: `declined`, and only that is.
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 42);
        driver.answer(1, Answer::Dismiss);
        let no = as_error(refusal(&plugin, 42));
        assert_eq!(no.kind(), kind::DECLINED);
        assert!(!no.is_no_terminal() && !no.text().contains(NO_TERMINAL));
        // A terminal that leaves with a question open did not say no either.
        the_plugin_asks(&mut driver, &plugin, Some(serving), 43);
        assert!(driver.question(1).is_some());
        driver.detach(1);
        let left = as_error(refusal(&plugin, 43));
        assert!(
            left.kind() == kind::NEEDS_USER && left.is_no_terminal(),
            "{}",
            left.text()
        );
    }

    /// A TERMINAL'S LEAVING COMES BACK THOUGH A PLUGIN ASKS AGAIN EACH
    /// TIME ITS QUESTION ENDS, and the question asked after the terminal
    /// left is refused in the words the one it left open is. The plugin,
    /// played, serves a request of the terminal's view and asks the
    /// person; whenever a question of its own is refused it asks the same
    /// again. IT HAS AN END OF ITS OWN (`most` questions, three bursts of
    /// them), so that a leaving that lasts as long as the plugin asks
    /// ends too, and says so.
    ///
    /// FAULTS CAUGHT: the terminal's questions decided while it is still
    /// there, with a burst after each (every new question is put before
    /// the terminal that leaves, and the plugin asks to its own end); a
    /// question asked after its terminal left refused in a script's
    /// words (the second refusal reads "declined", a person's own no).
    #[tokio::test]
    async fn a_terminals_leaving_comes_back_though_a_plugin_asks_again_each_time_it_is_refused() {
        const AGAIN: &str = "again";
        let most = 3 * BURST;
        let (mut driver, _plugin, _home) = a_driver("ask-again", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let asked = std::rc::Rc::new(std::cell::Cell::new(0u64));
        let told = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let (counted, kept) = (asked.clone(), told.clone());
        let mut serving = None;
        let plugin = Acting::of(move |instance, heard: &Envelope| {
            match (heard.in_reply_to, heard.method.as_str()) {
                // The view's request: what the plugin serves from now on.
                (None, "buy") => serving = Some(heard.request),
                // A question of its own was refused. (What the first two
                // were told is kept.)
                (Some(_), ERROR) => {
                    if kept.borrow().len() < 2 {
                        let words = psio::from_pssz::<String>(&heard.body).unwrap_or_default();
                        kept.borrow_mut().push(words);
                    }
                }
                _ => return vec![],
            }
            if counted.get() == most {
                return vec![];
            }
            counted.set(counted.get() + 1);
            let question = host::Question {
                title: "Really?".to_string(),
                text: "buy it".to_string(),
                choices: vec!["Yes".to_string(), "No".to_string()],
            };
            vec![to_the_host(
                instance,
                serving,
                counted.get(),
                "ask",
                psio::to_pssz(&(question,)),
            )]
        });
        assert!(driver.broker.add_plugin(AGAIN, Box::new(plugin)));
        let view = Fake::default();
        driver.open_view(1, AGAIN, Box::new(view.clone()));
        driver.settle();
        view.will_send(AGAIN, 7, "buy", b"");
        driver.tell_view(1, AGAIN, "poke", vec![]);
        driver.settle();
        let open = driver.question(1).is_some();
        driver.detach(1);
        let told = told.borrow();
        assert_eq!(
            (open, asked.get() < most, told.len(), told.get(1)),
            (true, true, 2, told.first()),
            "the plugin asked {} times of at most {most}",
            asked.get()
        );
    }

    /// The plugin of another app, `mall`.
    fn a_mall(driver: &mut Driver) -> Fake {
        let mall = Fake::default();
        assert!(driver.broker.add_plugin("mall", Box::new(mall.clone())));
        // (No fuel app in these tests: nothing is loaded from a node.)
        driver.broker.set_fuel_app("");
        driver.settle();
        mall
    }

    /// `seat` opens mall's view, which asks mall's plugin, which asks
    /// shop's (as mall's request `number`): what shop's plugin submits
    /// while it serves that crosses apps. Shop's number for the request.
    fn the_mall_asks_the_shop(
        driver: &mut Driver,
        mall: &Fake,
        shop: &Fake,
        seat: SeatId,
        number: u64,
    ) -> u64 {
        let view = Fake::default();
        driver.open_view(seat, "mall", Box::new(view.clone()));
        driver.settle();
        view.will_send("mall", 9, "checkout", b"");
        driver.tell_view(seat, "mall", "poke", vec![]);
        driver.settle();
        let at_mall = mall.got().last().unwrap().request;
        mall.will_say(Envelope {
            instance: mall.instance(),
            request: number,
            to: "shop".to_string(),
            method: "pay".to_string(),
            on_behalf_of: Some(at_mall),
            ..Envelope::default()
        });
        driver.broker.notify("mall", "poke", vec![]);
        driver.settle();
        let asked = shop.got().last().unwrap().clone();
        assert_eq!(asked.method, "pay");
        asked.request
    }

    /// Shop's plugin submits one action of its own service while it
    /// serves `serving`, as its request `number`.
    fn the_plugin_submits(driver: &mut Driver, plugin: &Fake, serving: u64, number: u64) {
        let actions = vec![an_action("credit", &[1, 2])];
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: HOST.to_string(),
            method: "submit".to_string(),
            body: psio::to_pssz(&(actions,)),
            on_behalf_of: Some(serving),
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
    }

    /// An action of a plugin's own service as the plugin hands it to the
    /// host: the method by its number, the service not named.
    pub(crate) fn an_action(method: &str, data: &[u8]) -> host::Action {
        host::Action {
            method: a_method(method),
            data: data.to_vec(),
            service: None,
        }
    }

    /// The number of the method a test names: a name's, and not 0.
    pub(crate) fn a_method(name: &str) -> psibase::MethodNumber {
        let number = psibase::MethodNumber::from_name(name);
        assert_ne!(number.value, 0, "{name} names a method");
        number
    }

    #[test]
    fn nobody_to_ask_consumes_nothing() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("consumes");
        let mall = a_mall(&mut driver);
        // Terminal 1's request leads to a transaction that crosses apps;
        // the terminal has left when the plugin submits it. No view's open
        // request is behind it any more: the host's refusal of that (see
        // `a_transaction_no_view_asked_for_…`), and nobody's "no".
        let serving = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 11);
        driver.detach(1);
        the_plugin_submits(&mut driver, &plugin, serving, 51);
        assert_eq!(refusal(&plugin, 51), not_sent(&plain_submit("shop")));
        // Nothing is kept of it: no transaction waits for a word, a key
        // or the head; none is open in the broker; no host call of it is
        // open, so the vault cannot be asked to sign for it; the key was
        // never reached, and the node never asked for the head.
        assert!(driver.waiting.is_empty(), "no transaction waits");
        assert_eq!(driver.broker.open_transactions(), 0);
        assert_eq!(
            driver.heads_asked, 0,
            "it came to the key and the head it is signed against"
        );
        // Nobody was asked in its place, and nothing was approved: the
        // terminal that is still there has no question, and nothing was
        // given beforehand in its name.
        assert!(driver.question(2).is_none() && driver.term(2).unattended.is_none());
        assert!(
            !driver.questions_open() && driver.question_since.is_none(),
            "no question was opened: no wait was paused"
        );
        // The same for a question: refused, and nothing is open.
        the_plugin_asks(&mut driver, &plugin, Some(serving), 52);
        assert!(as_error(refusal(&plugin, 52)).is_no_terminal());
        assert!(driver
            .seats()
            .iter()
            .all(|seat| driver.question(*seat).is_none()));
    }

    #[tokio::test]
    async fn what_nobody_could_be_asked_is_asked_when_a_terminal_is_there() {
        let (mut driver, plugin, _one, two, _home) = two_terminals("askable");
        let mall = a_mall(&mut driver);
        // A question: nobody's first, then the same for terminal 2's
        // request: asked there, and its answer is the plugin's answer.
        the_plugin_asks(&mut driver, &plugin, None, 41);
        assert!(as_error(refusal(&plugin, 41)).is_no_terminal());
        let serving = the_view_asks(&mut driver, &plugin, &two, 2);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 42);
        assert_eq!(
            driver.question(2).map(|q| q.title.as_str()),
            Some("Really?")
        );
        driver.answer(2, Answer::Choice(0));
        assert_eq!(plugin.replies(42), [(OK.to_string(), psio::to_pssz(&0u32))]);
        // A transaction that crosses apps: for a terminal that left no
        // view asks any more; the same transaction for terminal 2 is put
        // before the person there (the node is not reached in this test:
        // the action is shown as what it is).
        let gone = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 11);
        driver.detach(1);
        the_plugin_submits(&mut driver, &plugin, gone, 51);
        assert_eq!(refusal(&plugin, 51), not_sent(&plain_submit("shop")));
        let here = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 2, 12);
        the_plugin_submits(&mut driver, &plugin, here, 52);
        let end = Instant::now() + Duration::from_secs(60);
        while driver.question(2).is_none() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let question = driver
            .question(2)
            .expect("the transaction is put before the person at terminal 2");
        assert_eq!(question.title, "Sign this transaction?");
        assert!(
            matches!(question.kind, QuestionKind::Sign { .. }) && plugin.replies(52).is_empty()
        );
        // And that person's own no is theirs: `declined`.
        driver.answer(2, Answer::Dismiss);
        assert_eq!(as_error(refusal(&plugin, 52)).kind(), kind::DECLINED);
    }

    // -----------------------------------------------------------------
    // A transaction no view asked for (`Driver::view_that_asked`)

    const NO_LONGER_OPEN: &str =
        "host: the request of a view that this transaction answers is no longer open";

    /// How a transaction no view asked for is refused: in the words it was
    /// always refused in, and then which condition of sending in the
    /// background failed.
    fn not_sent(why: &str) -> String {
        format!("host: no view asked for this transaction: {why}")
    }
    /// Condition 1: a plain `submit` nobody's view asked for.
    fn plain_submit(app: &str) -> String {
        format!("{app}'s plugin sent it with `submit`, which would have the person asked: in the background a plugin sends with `submit_under`, with words that say what it is")
    }
    /// Condition 8: the switch.
    fn switched_off(app: &str, user: &str) -> String {
        format!("\"Background transactions\" is not switched on for {app} as {user} on this device")
    }

    /// From here on the driver CAN sign: alice's key is in a vault of this
    /// test's own and unlocked (an unlocked key is the user's, whichever
    /// terminal asks, and nobody's transaction finds it open too), so a
    /// transaction that is approved asks the node for the head, and is
    /// signed when a test hands the head in ([`the_head_comes`]). No node
    /// is asked and nothing is pushed: both are tasks, and these tests
    /// never let one run.
    pub(crate) fn alice_can_sign(driver: &mut Driver, home: &OwnHome) {
        has_a_locked_key(driver, home);
        let key = driver.user.clone();
        driver.vault.unlock(&key, "a passphrase").unwrap();
        assert!(driver.vault.is_unlocked(&key));
    }

    /// The driver's user has a key in a vault of this test's own, LOCKED
    /// (its passphrase: "a passphrase").
    pub(crate) fn has_a_locked_key(driver: &mut Driver, home: &OwnHome) {
        let key = driver.user.clone();
        driver.vault = VaultClient::of_a_test(&Home(home.0.clone()));
        driver.vault.generate(&key, "a passphrase").unwrap();
        // (Locked and opened again with its password, the vault holds no key open.)
        driver.vault.lock_now().unwrap();
        driver.vault.unlock_vault("a test's own password").unwrap();
        assert!(!driver.vault.is_unlocked(&key), "the key is locked");
        driver.key = Some(key);
    }

    /// The head a node gives a signer that asks it: it names its head,
    /// block 7, under the pair a chain boots with.
    fn a_head() -> psibase::SigningHead {
        // (A block's id begins with its number.)
        let mut id = [7; 32];
        id[..4].copy_from_slice(&7u32.to_be_bytes());
        psibase::SigningHead::of_block(
            7,
            &id.into(),
            TimePointSec::from_ticks(1_800_000_000),
            psibase::claim_gas::DEFAULT_PAIR,
        )
    }

    /// What auth-sig answers of the driver's user, in these tests: a record
    /// whose owner and active key are the user's key in the test's vault,
    /// stored with the hash of some code, "code A"
    /// (`crate::checker::tests::made_up`; the user has no key there: no
    /// record).
    pub(crate) fn the_users_record(driver: &Driver) -> Vec<u8> {
        match driver.vault.public_key(&driver.user) {
            Ok(key) => crate::checker::tests::record_holding(&key, "code A"),
            Err(_) => crate::checker::tests::NO_RECORD.to_vec(),
        }
    }

    /// What a node gives a signer that asks it: the head ([`a_head`]), and
    /// what its key's claim takes its checker from: the keys the user's
    /// record holds ([`the_users_record`]), on the tests' network of key
    /// checkers; and of no account's code (the transactions these tests
    /// hand a head to carry no evidence).
    fn the_node_gives(
        driver: &Driver,
    ) -> Result<(
        psibase::SigningHead,
        crate::checker::ForClaim,
        crate::checker::EvidenceCode,
    )> {
        Ok((
            a_head(),
            crate::checker::tests::for_claim(&driver.user, &the_users_record(driver)),
            crate::checker::EvidenceCode::default(),
        ))
    }

    /// THE NODE'S ANSWER COMES to the one signing that asked it for the
    /// head since this was last asked: handed in as the request's task
    /// would hand it ([`Msg::SigningHead`]), and what follows is carried
    /// out. `false`: no transaction got past the key to the head, or more
    /// than one waits, or the head was asked for more than once.
    fn the_head_comes(driver: &mut Driver) -> bool {
        let asked = std::mem::take(&mut driver.heads_asked);
        let waits: Vec<u64> = driver.waiting.keys().copied().collect();
        if asked != 1 || waits.len() != 1 {
            return false;
        }
        let result = the_node_gives(driver);
        driver.handle(Msg::SigningHead {
            id: waits[0],
            result,
        });
        driver.settle();
        true
    }

    /// Whether the plugin's request `number` was SIGNED and handed to be
    /// pushed, since this was last asked: it got past the key and asked
    /// for the head, once; with the head ([`the_head_comes`]) nothing of
    /// it waits, and the plugin has no answer yet (a signature that was
    /// not made is answered at once, with why; the push's answer never
    /// comes here).
    fn was_signed(driver: &mut Driver, plugin: &Fake, number: u64) -> bool {
        the_head_comes(driver) && driver.waiting.is_empty() && plugin.replies(number).is_empty()
    }

    /// That nothing reached a key, and nothing is kept to reach one later.
    #[track_caller]
    fn nothing_was_signed(driver: &Driver) {
        assert_eq!(
            driver.heads_asked, 0,
            "a transaction went to the key and the head"
        );
        assert!(driver.waiting.is_empty(), "a transaction waits");
    }

    // -----------------------------------------------------------------
    // The order of a signing (`doc/consensus/claims.md`, section 8)

    /// What happened, in the order it happened: what the person did, as a
    /// test does it, and what the node was asked, as the node got it.
    type Story = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// What a test's node answers a request with: a status, header lines
    /// and a body.
    type NodeSays = (&'static str, String, Vec<u8>);

    /// A node that gives a signer `head`, answers auth-sig's query for an
    /// account's keys with the next of `records` and the asking for the
    /// network's key checkers with the next of `checkers` (of each the
    /// last, once they are used up), refuses every push with `refusal`
    /// (status 500, whose body is the answer of a refused push), and knows
    /// nothing else (404). It writes each asking for the head, each for the
    /// keys, each for the checkers and each push into the story when it
    /// gets it; AND EACH ASKING OF `setcode` FOR THE CODE ACCOUNTS HOLD
    /// ([`CODE_ASKED`]), which a transaction with no evidence never makes.
    /// The second value: every request it got, whole.
    async fn a_node_that_tells(
        story: &Story,
        head: psibase::SigningHead,
        records: Vec<Vec<u8>>,
        checkers: Vec<NodeSays>,
        refusal: String,
    ) -> (Node, std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>) {
        a_node_that_tells_of_code(story, head, records, checkers, Vec::new(), refusal).await
    }

    /// What a test's node writes into the story where `setcode` is asked
    /// for the code that the accounts of a transaction's evidence hold.
    const CODE_ASKED: &str = "the node is asked for the code of the evidence's accounts";

    /// [`a_node_that_tells`], with what `setcode` answers where it is asked
    /// for the code accounts hold: for the n-th signing the n-th of `codes`
    /// (a signing begins where the head is asked for; of them the last,
    /// once they are used up; with none, 404 as for anything else it does
    /// not know). However often it is asked within one signing, it answers
    /// the same.
    async fn a_node_that_tells_of_code(
        story: &Story,
        head: psibase::SigningHead,
        records: Vec<Vec<u8>>,
        checkers: Vec<NodeSays>,
        codes: Vec<NodeSays>,
        refusal: String,
    ) -> (Node, std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>) {
        use crate::checker::tests::{is_code_asked, is_record_asked, record_answer};
        use crate::checkers::tests::CHECKERS_LINE;
        use crate::node::tests::{head_answer, node_playing, HEAD_LINE};
        let story = story.clone();
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let listed = std::sync::atomic::AtomicUsize::new(0);
        let signings = std::sync::atomic::AtomicUsize::new(0);
        let (node, _, whole) = node_playing(move |line, request| {
            let tell = |what: &str| story.lock().unwrap().push(what.to_string());
            if line == HEAD_LINE {
                tell("the node is asked for the head");
                signings.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                head_answer(&head)
            } else if is_record_asked(line, request) {
                tell("the node is asked for the account's keys");
                let at = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                record_answer(records[at.min(records.len() - 1)].clone())
            } else if is_code_asked(line, request) {
                tell(CODE_ASKED);
                let at = signings
                    .load(std::sync::atomic::Ordering::SeqCst)
                    .saturating_sub(1);
                match codes.is_empty() {
                    true => ("404 Not Found", String::new(), Vec::new()),
                    false => codes[at.min(codes.len() - 1)].clone(),
                }
            } else if line == CHECKERS_LINE {
                tell("the node is asked for the network's key checkers");
                let at = listed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                checkers[at.min(checkers.len() - 1)].clone()
            } else if line.starts_with("POST /push_transaction") {
                tell("the transaction is pushed");
                (
                    "500 Internal Server Error",
                    String::new(),
                    refusal.clone().into_bytes(),
                )
            } else {
                ("404 Not Found", String::new(), Vec::new())
            }
        })
        .await;
        (node, whole)
    }

    /// THE ORDER OF A SIGNING. The person's yes and the key's passphrase
    /// come first; THEN the node is asked for the head, once, over the
    /// connection psicl has; then the transaction is made for the block
    /// that head names, signed and pushed, once. Nothing a person waits on
    /// comes between the head and the signature.
    ///
    /// What is pushed names the head's block by its index and states the
    /// budget of one signature under the head's pair, and its proof is the
    /// key's signature of the hash of that block's whole id and the
    /// transaction's id: not of the id.
    ///
    /// The node refuses the push as a transaction is refused that names a
    /// block the chain does not hold: in the ONE wording the node and
    /// Transact both say (`psibase::NAMES_NO_BLOCK`), which reaches psicl
    /// in two forms, the node's own plain words and its answer to a
    /// service's abort. It does not say that another block was signed than
    /// is there: the plugin is told, in the refusal's words, and nothing is
    /// signed again. (psicl tells this refusal from no other: it passes
    /// the words on.)
    #[tokio::test]
    async fn the_head_is_asked_once_after_the_yes_and_the_passphrase_and_a_refused_push_is_not_signed_again(
    ) {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        use p256::pkcs8::DecodePublicKey;
        let words = psibase::NAMES_NO_BLOCK;
        let hex: String = words.bytes().map(|b| format!("{b:02x}")).collect();
        let refusals = [
            // The node's own words, as it writes them where no service ran.
            ("the node's plain words", words.to_string()),
            // The same words from Transact, as the node answers a service's abort.
            (
                "the answer to Transact's abort",
                crate::refusal::answer("service", "", &hex, words),
            ),
        ];
        for (at, (form, answer)) in refusals.into_iter().enumerate() {
            let (mut driver, shop, _one, _two, home) = two_terminals(&format!("order-{at}"));
            let mall = a_mall(&mut driver);
            has_a_locked_key(&mut driver, &home);
            // The head the node gives: its newest final block, 387, three
            // behind its head, under a pair of the chain's own (not the
            // one a chain boots with).
            let head = psibase::SigningHead {
                claimGasLimit: 9_000_000_000,
                claimGasSetup: 70_000,
                ..crate::node::tests::a_signing_head()
            };
            let story = Story::default();
            // The account's record, as auth-sig gives it: alice stored her
            // key with code that is NOT what the default checker of its
            // type holds on the tests' network.
            let record = crate::checker::tests::record_holding(
                &driver.vault.public_key("alice").unwrap(),
                "code B",
            );
            // (Its key checkers: none. It is a node of before the change,
            // which knows no such path; a key the record holds is signed
            // for there all the same.)
            let none = vec![crate::checkers::tests::no_such_path()];
            let (node, requests) =
                a_node_that_tells(&story, head, vec![record], none, answer).await;
            driver.node = node.clone();
            let tell = |what: &str| story.lock().unwrap().push(what.to_string());
            let asked = |driver: &Driver| {
                format!(
                    "asked: {}",
                    driver.question(2).map_or("nothing", |q| q.title.as_str())
                )
            };
            // (A request of this test's own, which the node answers after
            // whatever was sent to it before: an asking for the head that
            // came too early is in the story before the person's next
            // step is.)
            let nothing = number("nothing");

            // Terminal 2's view leads to a transaction that crosses apps:
            // it is put before the person there.
            let serving = the_mall_asks_the_shop(&mut driver, &mall, &shop, 2, 12);
            the_plugin_submits(&mut driver, &shop, serving, 52);
            let end = Instant::now() + Duration::from_secs(60);
            while driver.question(2).is_none() && Instant::now() < end {
                driver.step(Duration::from_millis(50)).await;
            }
            tell(&asked(&driver));
            let _ = node.schema(nothing).await;
            tell("the person says yes");
            driver.answer(2, Answer::Choice(0));
            tell(&asked(&driver));
            let _ = node.schema(nothing).await;
            tell("a wrong passphrase");
            driver.answer(2, Answer::Text("not the passphrase".to_string()));
            tell(&asked(&driver));
            let _ = node.schema(nothing).await;
            tell("the passphrase");
            driver.answer(2, Answer::Text("a passphrase".to_string()));
            tell(&asked(&driver));
            // The head comes; the transaction is signed and pushed; the
            // node's refusal comes back and the plugin is told.
            while shop.replies(52).is_empty() && Instant::now() < end {
                driver.step(Duration::from_millis(50)).await;
            }
            for (how, said) in shop.replies(52) {
                tell(&format!(
                    "the plugin is told, {how}: {}",
                    psio::from_pssz::<String>(&said).unwrap_or_default()
                ));
            }
            // (What would sign again by itself has had its turn.)
            let _ = node.schema(nothing).await;
            driver.settle();
            let _ = node.schema(nothing).await;

            let happened = story.lock().unwrap().clone();
            assert_eq!(
                happened,
                [
                    "asked: Sign this transaction?".to_string(),
                    "the person says yes".to_string(),
                    "asked: Passphrase of your key".to_string(),
                    "a wrong passphrase".to_string(),
                    "asked: Passphrase of your key".to_string(),
                    "the passphrase".to_string(),
                    "asked: nothing".to_string(),
                    "the node is asked for the head".to_string(),
                    "the node is asked for the account's keys".to_string(),
                    "the node is asked for the network's key checkers".to_string(),
                    "the transaction is pushed".to_string(),
                    format!(
                        "the plugin is told, {ERROR}: {}",
                        failure(kind::CHAIN, words)
                    ),
                ],
                "refused in the form: {form}"
            );

            // WHAT WAS PUSHED.
            let pushed: Vec<Vec<u8>> = requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.starts_with(b"POST /push_transaction"))
                .map(|request| crate::node::tests::body_of(request))
                .collect();
            let signed: psibase::SignedTransaction = psio::from_pssz(&pushed[0]).unwrap();
            let stated = signed.transaction.decode().unwrap();
            let id = psibase::sha256(signed.transaction.bytes());
            let key = p256::ecdsa::VerifyingKey::from(
                p256::PublicKey::from_public_key_der(&driver.vault.spki("alice").unwrap()).unwrap(),
            );
            let signature = p256::ecdsa::Signature::from_slice(&signed.proofs[0]).unwrap();
            let is_of = |hash: &[u8; 32]| key.verify_prehash(hash, &signature).is_ok();
            assert_eq!(
                (
                    stated.tapos.refBlockIndex,
                    Some(stated.tapos.claimBudget),
                    is_of(&psibase::signed_hash(&head.refBlockId, &id)),
                    is_of(&id),
                ),
                (3, head.signature_budget(1), true, false),
                "refused in the form: {form}"
            );
            // THE KEY'S CLAIM names the checker the account's record holds
            // beside that key, which is not the default one of its type.
            let claims: Vec<(psibase::Checksum256, Vec<u8>)> = stated
                .claims
                .iter()
                .map(|claim| {
                    (
                        crate::checker::tests::bytes_of(claim),
                        claim.rawData[..].to_vec(),
                    )
                })
                .collect();
            assert_eq!(
                claims,
                [(
                    crate::checker::tests::made_up("code B"),
                    driver.vault.spki("alice").unwrap()
                )],
                "refused in the form: {form}"
            );
        }
    }

    /// One signing through the driver whole: terminal 2's view leads to a
    /// transaction that crosses apps, the person there says yes, and the
    /// plugin's request `number` is answered. What it was answered: the
    /// refusal's words.
    async fn alice_signs_one(
        driver: &mut Driver,
        mall: &Fake,
        shop: &Fake,
        asks: u64,
        number: u64,
    ) -> String {
        let serving = the_mall_asks_the_shop(driver, mall, shop, 2, asks);
        the_plugin_submits(driver, shop, serving, number);
        let end = Instant::now() + Duration::from_secs(60);
        while driver.question(2).is_none() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        driver.answer(2, Answer::Choice(0));
        while shop.replies(number).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        shop.replies(number)
            .pop()
            .map(|(_, said)| psio::from_pssz::<String>(&said).unwrap_or_default())
            .unwrap_or_else(|| "no answer".to_string())
    }

    /// THE ACCOUNT'S RECORD IS READ FOR EVERY SIGNING, AND WHAT IT HOLDS
    /// BESIDE THE KEY IS WHAT THE CLAIM NAMES (gofractally/psibase#3275).
    /// Three transactions of alice, signed one after the other; between
    /// them she stores her key again, as the node tells it:
    ///
    /// 1. with the hash of one code ("code B"): the claim that is pushed
    ///    names that one;
    /// 2. with the hash of another ("code A"): the claim names that other
    ///    (the answer of the first signing was not kept);
    /// 3. with nothing beside the key: the plugin is told that, and nothing
    ///    is pushed (no checker stands in for the one that is not there).
    ///
    /// The node gives no key checkers (it is a node of before the change,
    /// and knows no such path): a key the record holds is signed for all
    /// the same, and nothing is said of the checkers nobody needed.
    #[tokio::test]
    async fn the_claim_names_the_checker_the_record_holds_now_and_none_where_it_holds_none() {
        use crate::checker::tests::made_up;
        let (mut driver, shop, _one, _two, home) = two_terminals("checker");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let key = driver.vault.public_key("alice").unwrap();
        let story = Story::default();
        // (The third: her key is the owner key, with nothing beside it; the
        // active key is another, with its checker.)
        let another = crate::checker::tests::pem(&crate::checker::tests::r1(0x22));
        let (node, requests) = a_node_that_tells(
            &story,
            crate::node::tests::a_signing_head(),
            vec![
                crate::checker::tests::record_holding(&key, "code B"),
                crate::checker::tests::record_holding(&key, "code A"),
                crate::checker::tests::record(
                    crate::checker::tests::pair_hash(&key, [0; 32].into()),
                    crate::checker::tests::pair(&another, "code A"),
                    Vec::new(),
                ),
            ],
            vec![crate::checkers::tests::no_such_path()],
            psibase::NAMES_NO_BLOCK.to_string(),
        )
        .await;
        driver.node = node;
        let spki = driver.vault.spki("alice").unwrap();
        let pushed = |requests: &std::sync::Mutex<Vec<Vec<u8>>>| first_claims(requests, &spki);

        let requests = requests.as_ref();
        let first = alice_signs_one(&mut driver, &mall, &shop, 12, 52).await;
        assert_eq!(
            (pushed(requests), first),
            (
                vec![(made_up("code B"), true)],
                failure(kind::CHAIN, psibase::NAMES_NO_BLOCK)
            )
        );
        let second = alice_signs_one(&mut driver, &mall, &shop, 13, 53).await;
        assert_eq!(
            (pushed(requests), second),
            (
                vec![(made_up("code B"), true), (made_up("code A"), true)],
                failure(kind::CHAIN, psibase::NAMES_NO_BLOCK)
            )
        );
        let third = alice_signs_one(&mut driver, &mall, &shop, 14, 54).await;
        assert_eq!(
            (pushed(requests).len(), third),
            (
                2,
                "the network holds no checker beside alice's owner key: nothing was signed"
                    .to_string()
            )
        );
        // The record was asked for at each signing, after the head, and
        // the network's key checkers after it.
        let asked: Vec<String> = story.lock().unwrap().clone();
        assert_eq!(
            asked,
            [
                "the node is asked for the head",
                "the node is asked for the account's keys",
                "the node is asked for the network's key checkers",
                "the transaction is pushed",
                "the node is asked for the head",
                "the node is asked for the account's keys",
                "the node is asked for the network's key checkers",
                "the transaction is pushed",
                "the node is asked for the head",
                "the node is asked for the account's keys",
                "the node is asked for the network's key checkers",
            ]
        );
    }

    /// What was pushed to a test's node so far (`requests`: every request
    /// it got, whole): of each transaction's first claim, the 32 bytes it
    /// names its checker by, as they are packed, and whether the claim is
    /// of the key `spki`.
    fn first_claims(
        requests: &std::sync::Mutex<Vec<Vec<u8>>>,
        spki: &[u8],
    ) -> Vec<(psibase::Checksum256, bool)> {
        requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with(b"POST /push_transaction"))
            .map(|request| {
                let signed: psibase::SignedTransaction =
                    psio::from_pssz(&crate::node::tests::body_of(request)).unwrap();
                let claim = signed.transaction.decode().unwrap().claims.remove(0);
                (
                    crate::checker::tests::bytes_of(&claim),
                    claim.rawData[..] == spki[..],
                )
            })
            .collect()
    }

    /// A TRANSACTION THAT WAS SENT MARKS THE BAR OF THE TERMINAL IT WAS
    /// SIGNED FOR, AND OF NO OTHER; ONE THAT WAS NOT SENT MARKS NONE. Alice
    /// signs two at terminal 2, one after the other:
    ///
    /// 1. her record holds nothing beside her key: the plugin is told so,
    ///    nothing is pushed, and no terminal has a mark;
    /// 2. the next is signed and pushed, and the node refuses it. It was
    ///    SENT all the same (sent and refused is sent): terminal 2 has the
    ///    mark, and terminal 1, where a view of the same app is open, has
    ///    none.
    ///
    /// What each terminal's screen makes of it is on its bar: the up arrow
    /// before the account at terminal 2, the bar's line at terminal 1.
    ///
    /// THE FAULTS: the mark never left at a push's end; the mark left where
    /// a transaction comes to be signed, sent or not; the mark left for
    /// every terminal there is; a mark that is not the line's one cell.
    #[tokio::test]
    async fn a_sent_transaction_marks_the_bar_of_the_terminal_it_was_signed_for_and_one_not_sent_marks_none(
    ) {
        let (mut driver, shop, _one, _two, home) = two_terminals("sent-mark");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let key = driver.vault.public_key("alice").unwrap();
        let story = Story::default();
        let another = crate::checker::tests::pem(&crate::checker::tests::r1(0x22));
        let (node, requests) = a_node_that_tells(
            &story,
            crate::node::tests::a_signing_head(),
            vec![
                // (The first: her key is the owner key, with nothing beside
                // it; the active key is another, with its checker.)
                crate::checker::tests::record(
                    crate::checker::tests::pair_hash(&key, [0; 32].into()),
                    crate::checker::tests::pair(&another, "code A"),
                    Vec::new(),
                ),
                crate::checker::tests::record_holding(&key, "code B"),
            ],
            vec![crate::checkers::tests::no_such_path()],
            psibase::NAMES_NO_BLOCK.to_string(),
        )
        .await;
        driver.node = node;
        let pushes = |requests: &std::sync::Mutex<Vec<Vec<u8>>>| {
            let all = requests.lock().unwrap();
            all.iter()
                .filter(|request| request.starts_with(b"POST /push_transaction"))
                .count()
        };
        // (Which terminals have the mark: 1, 2.)
        let marks = |driver: &Driver| (driver.term(1).sent, driver.term(2).sent);

        // 1. REFUSED BEFORE IT WAS SENT: no mark.
        let first = alice_signs_one(&mut driver, &mall, &shop, 12, 52).await;
        assert_eq!(
            (pushes(&requests), first.as_str(), marks(&driver)),
            (
                0,
                "the network holds no checker beside alice's owner key: nothing was signed",
                (false, false)
            )
        );
        // 2. SENT, AND REFUSED BY THE NODE: the mark, for the terminal it
        // was signed for.
        let second = alice_signs_one(&mut driver, &mall, &shop, 13, 53).await;
        assert_eq!(
            (pushes(&requests), second, marks(&driver)),
            (
                1,
                failure(kind::CHAIN, psibase::NAMES_NO_BLOCK),
                (false, true)
            )
        );
        // ON THE BARS, as each terminal's screen takes it at its next turn.
        // (No app is in front: the bar says `home`. The trial of the key is
        // none of this test's.)
        let bar = |driver: &mut Driver, seat: SeatId| {
            let answered = renewal::KeyTrial::Answered;
            let mut screen = crate::tui::App::new(
                driver,
                seat,
                false,
                Vec::new(),
                answered,
                "psibase.test",
                (100, 20),
            );
            screen.settle(driver);
            let text = screen.grid(driver).to_text();
            let first = text.lines().next().unwrap_or_default().trim();
            first
                .split(" @ psibase.test")
                .next()
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(
            (bar(&mut driver, 1), bar(&mut driver, 2)),
            (
                "psicl  home │ alice".to_string(),
                "psicl  home ↑ alice".to_string()
            )
        );
    }

    /// AFTER A PUSH REFUSED FOR ITS SEQUENCE, THE NEXT TRANSACTION IS SIGNED
    /// ABOVE THE LAST SEQUENCE THE NODE NAMED (gofractally/psibase#2512).
    /// A sequence is the head block's time in seconds, or one above the
    /// last this process signed for the account. Another signer of alice's
    /// ran ahead of that clock: the node refuses her transaction in
    /// Accounts' words, which name the last sequence her account used,
    /// 3,000 above the head's time (a chain takes one up to 3,600 ahead).
    /// She tries again, as she is told to. The sequence of the first push
    /// is not above the one named (the refusal is an honest one); the
    /// sequence of the second is. Without the line that holds it
    /// ([`Driver::push_ended`]) each try is one above this process's last,
    /// and is refused the same, as many times as the other signer ran
    /// ahead.
    ///
    /// (The memory of sequences is the process's, one for every test that
    /// signs as alice; each signing raises it by one, and there are far
    /// fewer than 3,000 of them.)
    #[tokio::test]
    async fn after_a_push_refused_for_its_sequence_the_next_is_signed_above_the_last_the_node_named(
    ) {
        let (mut driver, shop, _one, _two, home) = two_terminals("sequence-named");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let key = driver.vault.public_key("alice").unwrap();
        let head = crate::node::tests::a_signing_head();
        let named = head.headTime.ticks() + 3_000;
        // (The node's words name the refused sequence too; nothing reads it.)
        let words = format!(
            "transaction sequence {} is not above the last of alice, {named}: this or a later transaction of the account was applied",
            head.headTime.ticks()
        );
        let hex: String = words.bytes().map(|b| format!("{b:02x}")).collect();
        let (node, requests) = a_node_that_tells(
            &Story::default(),
            head,
            vec![crate::checker::tests::record_holding(&key, "code A")],
            vec![crate::checkers::tests::no_such_path()],
            crate::refusal::answer("service", "", &hex, &words),
        )
        .await;
        driver.node = node;
        let told = [
            alice_signs_one(&mut driver, &mall, &shop, 12, 52).await,
            alice_signs_one(&mut driver, &mall, &shop, 13, 53).await,
        ];
        // The sequence of each transaction that was pushed, in their order.
        let sequences: Vec<Option<i64>> = requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with(b"POST /push_transaction"))
            .map(|request| {
                let signed: psibase::SignedTransaction =
                    psio::from_pssz(&crate::node::tests::body_of(request)).unwrap();
                let header = signed.transaction.decode().unwrap().tapos;
                match header.replay_protection() {
                    psibase::ReplayProtection::Sequenced { sequence } => Some(sequence),
                    psibase::ReplayProtection::Hash { .. } => None,
                }
            })
            .collect();
        let above: Vec<bool> = sequences
            .iter()
            .map(|sequence| sequence.is_some_and(|sequence| sequence > named))
            .collect();
        assert_eq!(
            above,
            [false, true],
            "the sequences pushed: {sequences:?}; the last the node named: {named}; the plugin was told: {told:?}"
        );
    }

    /// A KEY NO RECORD HOLDS, THROUGH THE DRIVER WHOLE
    /// (gofractally/psibase#3275). alice's account has no auth-sig record,
    /// as the node tells it (an account of an auth service that stores no
    /// key). She signs one transaction for each of `checkers`, one after
    /// the other, on a node that answers the n-th asking for the network's
    /// key checkers with the n-th of them and refuses every push.
    ///
    /// What came of it: of each transaction that was pushed, the 32 bytes
    /// its first claim names its checker by, as they are packed, and
    /// whether that claim is of her key; what the plugin was answered each
    /// time; and what the node was asked, in the order it was asked.
    async fn alice_who_has_no_record_signs(
        name: &str,
        checkers: Vec<NodeSays>,
    ) -> (Vec<(psibase::Checksum256, bool)>, Vec<String>, Vec<String>) {
        let (mut driver, shop, _one, _two, home) = two_terminals(name);
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let story = Story::default();
        let times = checkers.len() as u64;
        let (node, requests) = a_node_that_tells(
            &story,
            crate::node::tests::a_signing_head(),
            vec![crate::checker::tests::NO_RECORD.to_vec()],
            checkers,
            psibase::NAMES_NO_BLOCK.to_string(),
        )
        .await;
        driver.node = node;
        let spki = driver.vault.spki("alice").unwrap();
        let mut answered = Vec::new();
        for at in 0..times {
            answered.push(alice_signs_one(&mut driver, &mall, &shop, 12 + at, 52 + at).await);
        }
        let asked = story.lock().unwrap().clone();
        (first_claims(requests.as_ref(), &spki), answered, asked)
    }

    /// What a node that tells ([`a_node_that_tells`]) is asked for signings
    /// made one after the other: for each, the head, the account's keys
    /// and the network's key checkers, in that order; then, where the
    /// signing was `pushed`, the push.
    fn asked_for(signings: &[bool]) -> Vec<String> {
        let mut asked = Vec::new();
        for pushed in signings {
            asked.push("the node is asked for the head".to_string());
            asked.push("the node is asked for the account's keys".to_string());
            asked.push("the node is asked for the network's key checkers".to_string());
            if *pushed {
                asked.push("the transaction is pushed".to_string());
            }
        }
        asked
    }

    /// A KEY NO RECORD HOLDS IS CLAIMED BY THE HASH OF THE CODE ITS TYPE'S
    /// CHECKER ACCOUNT HOLDS, AS THE NODE GIVES IT. verify-r1 holds code:
    /// the claim that is pushed names that code by its hash, all 32 bytes
    /// as the node's list has them (and not verify-k1's, which the list
    /// has first).
    #[tokio::test]
    async fn a_key_no_record_holds_is_pushed_with_the_hash_of_the_code_the_node_gives() {
        use crate::checker::tests::hash;
        use crate::checkers::tests::{checkers_answer, holds, K1_HOLDS, R1_HOLDS};
        use psibase::{VERIFY_K1, VERIFY_R1};
        let listed = checkers_answer(&[holds(VERIFY_K1, K1_HOLDS), holds(VERIFY_R1, R1_HOLDS)]);
        let came = alice_who_has_no_record_signs("checkers-id", vec![listed]).await;
        assert_eq!(
            came,
            (
                vec![(hash(R1_HOLDS), true)],
                vec![failure(kind::CHAIN, psibase::NAMES_NO_BLOCK)],
                asked_for(&[true])
            )
        );
    }

    /// THE NETWORK'S KEY CHECKERS ARE READ FOR EVERY SIGNING AND KEPT FOR
    /// NONE. Between two transactions the code of verify-r1 is replaced, as
    /// the node tells it: the second claim names the new code (the answer
    /// of the first signing was not kept). Both claims are of her one key:
    /// what the node answers for the checkers reaches the hash in the
    /// claim and nothing of the key.
    #[tokio::test]
    async fn the_networks_key_checkers_are_read_for_every_signing_and_the_code_held_now_is_claimed()
    {
        use crate::checker::tests::hash;
        use crate::checkers::tests::{checkers_answer, holds, P384_HOLDS, R1_HOLDS};
        use psibase::VERIFY_R1;
        let came = alice_who_has_no_record_signs(
            "checkers-anew",
            vec![
                checkers_answer(&[holds(VERIFY_R1, R1_HOLDS)]),
                checkers_answer(&[holds(VERIFY_R1, P384_HOLDS)]),
            ],
        )
        .await;
        let refused = failure(kind::CHAIN, psibase::NAMES_NO_BLOCK);
        assert_eq!(
            came,
            (
                vec![(hash(R1_HOLDS), true), (hash(P384_HOLDS), true)],
                vec![refused.clone(), refused],
                asked_for(&[true, true])
            )
        );
    }

    /// A NETWORK WHOSE CHECKERS HAVE NONE FOR THE KEY'S TYPE: the plugin is
    /// told that, and nothing is pushed. Nothing stands in for the hash
    /// that is not there, and nothing is tried again.
    #[tokio::test]
    async fn on_a_network_with_no_checker_for_the_keys_type_the_plugin_is_told_and_nothing_is_pushed(
    ) {
        use crate::checkers::tests::{checkers_answer, holds, K1_HOLDS};
        let listed = checkers_answer(&[holds(psibase::VERIFY_K1, K1_HOLDS)]);
        let came = alice_who_has_no_record_signs("checkers-none", vec![listed]).await;
        assert_eq!(
            came,
            (
                Vec::new(),
                vec!["this network cannot check a key of this type (verify-r1 holds no code it runs): nothing was signed".to_string()],
                asked_for(&[false])
            )
        );
    }

    /// A NODE THAT GIVES NO KEY CHECKERS AT ALL (one of before the change
    /// knows no such path): for a key no record holds, the plugin is told
    /// that in the node's words, and nothing is pushed.
    #[tokio::test]
    async fn on_a_node_that_gives_no_checkers_the_plugin_is_told_in_its_words_and_nothing_is_pushed(
    ) {
        use crate::checkers::tests::{no_such_path, NO_SUCH_PATH};
        let came = alice_who_has_no_record_signs("checkers-404", vec![no_such_path()]).await;
        assert_eq!(
            came,
            (
                Vec::new(),
                vec![format!("{NO_SUCH_PATH}: nothing was signed")],
                asked_for(&[false])
            )
        );
    }

    // -----------------------------------------------------------------
    // Evidence: the code its account holds (gofractally/psibase#3275)

    /// A piece of evidence that names `account`: a claim of 32 bytes
    /// `fill`, and a proof of 40 bytes `fill + 1`.
    fn a_piece(account: &str, fill: u8) -> Evidence {
        Evidence {
            verify_service: number(account),
            claim: vec![fill; 32],
            proof: vec![fill + 1; 40],
        }
    }

    /// What `setcode` answers a test's node's asking with: these rows, one
    /// for each account asked about, in the order asked.
    fn code_says(rows: &[serde_json::Value]) -> NodeSays {
        (
            "200 OK",
            "Content-Type: application/json\r\n".to_string(),
            crate::checker::tests::code_answer(rows),
        )
    }

    /// alice's record as these tests' node gives it unless a test says
    /// other: her key (its text), stored with the hash of some code,
    /// "code A" (`crate::checker::tests::made_up`).
    fn her_key_alone(key: &str) -> Vec<Vec<u8>> {
        vec![crate::checker::tests::record_holding(key, "code A")]
    }

    /// alice, who can sign, at shop's view on terminal 2, with shop's
    /// plugin, on a node that tells ([`a_node_that_tells_of_code`]).
    struct Shop {
        driver: Driver,
        plugin: Fake,
        view: Fake,
        _home: OwnHome,
        story: Story,
        /// Every request the node got, whole.
        requests: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
        /// alice's key, as a claim of it has it.
        spki: Vec<u8>,
    }

    /// The node gives the head, `records(her key's text)` for alice's
    /// keys, the tests' network of key checkers
    /// (`crate::checkers::tests::the_standard_checkers`) and `codes` for
    /// the code accounts hold, each as [`a_node_that_tells_of_code`] hands
    /// them out, and refuses every push. Shop's plugin may name shop, its
    /// validator and `verify-shp` (the host's list by account, which is
    /// not what these tests are about).
    async fn a_shop(
        name: &str,
        records: impl FnOnce(&str) -> Vec<Vec<u8>>,
        codes: Vec<NodeSays>,
    ) -> Shop {
        use crate::checkers::tests::{checkers_answer, the_standard_checkers};
        let (mut driver, plugin, _one, view, home) = two_terminals(name);
        alice_can_sign(&mut driver, &home);
        // (No fuel app in these tests: nothing is loaded from a node.)
        driver.broker.set_fuel_app("");
        driver
            .broker
            .set_allowed_verifiers("shop", numbers(&["shop", "shop+255", "verify-shp"]));
        let story = Story::default();
        let (node, requests) = a_node_that_tells_of_code(
            &story,
            crate::node::tests::a_signing_head(),
            records(&driver.vault.public_key("alice").unwrap()),
            vec![checkers_answer(&the_standard_checkers())],
            codes,
            psibase::NAMES_NO_BLOCK.to_string(),
        )
        .await;
        driver.node = node;
        let spki = driver.vault.spki("alice").unwrap();
        Shop {
            driver,
            plugin,
            view,
            _home: home,
            story,
            requests,
            spki,
        }
    }

    impl Shop {
        /// ONE TRANSACTION OF SHOP'S OWN through the driver whole: shop's
        /// view asks shop's plugin (as the view's request `local`), which
        /// sends one action of its own service with `evidence`
        /// (`submit_with`, as its request `request`). Nobody is asked
        /// about it: it is the app's own, started in its own view. What
        /// the plugin was answered: the refusal's words.
        async fn sends_with(
            &mut self,
            local: u64,
            request: u64,
            evidence: Vec<Evidence>,
        ) -> String {
            let serving = a_view_asks(&mut self.driver, &self.plugin, &self.view, 2, "shop", local);
            let actions = vec![an_action("credit", &[1, 2])];
            asks_host(
                &mut self.driver,
                &self.plugin,
                "shop",
                Some(serving),
                request,
                "submit_with",
                &(actions, evidence),
            );
            let end = Instant::now() + Duration::from_secs(60);
            while self.plugin.replies(request).is_empty() && Instant::now() < end {
                self.driver.step(Duration::from_millis(50)).await;
            }
            // (What would sign again by itself has had its turn: a request
            // of this test's own, which the node answers after whatever was
            // sent to it before.)
            let _ = self.driver.node.schema(number("nothing")).await;
            self.driver.settle();
            let _ = self.driver.node.schema(number("nothing")).await;
            self.plugin
                .replies(request)
                .pop()
                .map(|(_, said)| psio::from_pssz::<String>(&said).unwrap_or_default())
                .unwrap_or_else(|| "no answer".to_string())
        }

        /// What the node was asked, in the order it was asked.
        fn story(&self) -> Vec<String> {
            self.story.lock().unwrap().clone()
        }

        /// What was pushed so far: of each transaction, every claim (the
        /// 32 bytes it names its checker by, as they are packed, and its
        /// data), and every proof after the key's signature.
        fn pushed(&self) -> Vec<(Vec<(psibase::Checksum256, Vec<u8>)>, Vec<Vec<u8>>)> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.starts_with(b"POST /push_transaction"))
                .map(|request| {
                    let signed: psibase::SignedTransaction =
                        psio::from_pssz(&crate::node::tests::body_of(request)).unwrap();
                    let claims = signed
                        .transaction
                        .decode()
                        .unwrap()
                        .claims
                        .iter()
                        .map(|claim| {
                            (
                                crate::checker::tests::bytes_of(claim),
                                claim.rawData[..].to_vec(),
                            )
                        })
                        .collect();
                    (claims, signed.proofs[1..].to_vec())
                })
                .collect()
        }

        /// What `setcode` was asked, each time: the text of the query.
        fn code_asked(&self) -> Vec<String> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| {
                    let text = String::from_utf8_lossy(request).to_string();
                    let line = text.lines().next().unwrap_or_default().to_string();
                    crate::checker::tests::is_code_asked(&line, request)
                })
                .map(|request| {
                    String::from_utf8_lossy(&crate::node::tests::body_of(request)).to_string()
                })
                .collect()
        }
    }

    /// What a signing asks a node that tells, where the transaction carries
    /// evidence: [`asked_for`], with the code of the evidence's accounts
    /// asked last, before the push (where it was `pushed`).
    fn asked_with_evidence(signings: &[bool]) -> Vec<String> {
        let mut asked = Vec::new();
        for pushed in signings {
            asked.push("the node is asked for the head".to_string());
            asked.push("the node is asked for the account's keys".to_string());
            asked.push("the node is asked for the network's key checkers".to_string());
            asked.push(CODE_ASKED.to_string());
            if *pushed {
                asked.push("the transaction is pushed".to_string());
            }
        }
        asked
    }

    /// A PIECE OF EVIDENCE IS PUSHED WITH THE HASH OF THE CODE ITS ACCOUNT
    /// HOLDS. Shop's plugin names two accounts, shop and shop's validator;
    /// `setcode` says the code each holds, AND NO FLAG OF EITHER (none is
    /// asked for: the rows these tests' node gives have none). What is
    /// pushed: the key's claim, by the checker alice's record holds beside
    /// her key; then each piece's claim in the plugin's order, its data the
    /// plugin's bytes and its checker THE WHOLE HASH of its account's code,
    /// 32 bytes; and each piece's proof after the key's signature.
    ///
    /// THE FAULT: one account's hash claimed for both pieces (the proof of
    /// the other is then checked by code that is not its account's).
    #[tokio::test]
    async fn evidence_is_pushed_with_the_hash_of_the_code_its_account_holds() {
        use crate::checker::tests::{code_row, hash, hex, made_up, A_HASH};
        let other = made_up("other code");
        let rows = [code_row(A_HASH, 0), code_row(&hex(&other[..]), 0)];
        let mut shop = a_shop("evidence-id", her_key_alone, vec![code_says(&rows)]).await;
        let answered = shop
            .sends_with(7, 71, vec![a_piece("shop", 7), a_piece("shop+255", 5)])
            .await;
        assert_eq!(
            (shop.pushed(), answered),
            (
                vec![(
                    vec![
                        (made_up("code A"), shop.spki.clone()),
                        (hash(A_HASH), vec![7; 32]),
                        (other, vec![5; 32]),
                    ],
                    vec![vec![8; 40], vec![6; 40]],
                )],
                failure(kind::CHAIN, psibase::NAMES_NO_BLOCK),
            )
        );
    }

    /// THE CODE IS ASKED OF `setcode` ONCE FOR A SIGNING, for all the
    /// accounts its evidence names (an account that two pieces name: once),
    /// after the head, the account's keys and the network's key checkers,
    /// and before the push. THE FAULT: asked more than once for a signing
    /// (once for the list by account and once for the hash, say).
    #[tokio::test]
    async fn the_code_of_the_evidences_accounts_is_asked_once_for_a_signing() {
        use crate::checker::tests::{code_row, hex, made_up, A_HASH};
        let rows = [
            code_row(A_HASH, 0),
            code_row(&hex(&made_up("other code")[..]), 0),
        ];
        let mut shop = a_shop("evidence-once", her_key_alone, vec![code_says(&rows)]).await;
        let pieces = vec![
            a_piece("shop", 7),
            a_piece("shop+255", 5),
            a_piece("shop", 3),
        ];
        shop.sends_with(7, 71, pieces).await;
        assert_eq!(shop.story(), asked_with_evidence(&[true]));
    }

    /// WHAT `setcode` IS ASKED: the hash and the kind of each account's
    /// code, each account once in the order the pieces first name it, AND
    /// NO FLAG. THE FAULT: `flags` asked for with them (a host that asks a
    /// row's flag has it there to decide by, and an app's own checker
    /// carries none).
    #[tokio::test]
    async fn the_host_asks_setcode_for_the_hash_and_the_kind_of_the_code_and_for_no_flag() {
        use crate::checker::tests::{code_row, hex, made_up, A_HASH};
        let rows = [
            code_row(A_HASH, 0),
            code_row(&hex(&made_up("other code")[..]), 0),
        ];
        let mut shop = a_shop("evidence-query", her_key_alone, vec![code_says(&rows)]).await;
        let pieces = vec![
            a_piece("shop", 7),
            a_piece("shop+255", 5),
            a_piece("shop", 3),
        ];
        shop.sends_with(7, 71, pieces).await;
        assert_eq!(
            shop.code_asked(),
            [
                r#"query { a0: code(account: "shop") { codeHash vmType } a1: code(account: "shop+255") { codeHash vmType } }"#
            ]
        );
    }

    /// THE CODE IS READ FOR EVERY SIGNING AND KEPT FOR NONE. Between two
    /// transactions shop's code is replaced, as the node tells it: the
    /// second piece's claim names the new code. THE FAULT: what the first
    /// signing read kept for the second (a claim that names code the
    /// account no longer holds is checked by nothing).
    #[tokio::test]
    async fn the_code_of_evidence_is_read_for_every_signing_and_the_code_held_now_is_claimed() {
        use crate::checker::tests::{code_row, hash, hex, made_up, A_HASH};
        let newer = made_up("newer code");
        let codes = vec![
            code_says(&[code_row(A_HASH, 0)]),
            code_says(&[code_row(&hex(&newer[..]), 0)]),
        ];
        let mut shop = a_shop("evidence-anew", her_key_alone, codes).await;
        shop.sends_with(7, 71, vec![a_piece("shop", 7)]).await;
        shop.sends_with(8, 72, vec![a_piece("shop", 7)]).await;
        let named: Vec<psibase::Checksum256> = shop
            .pushed()
            .iter()
            .map(|(claims, _)| claims.last().unwrap().0)
            .collect();
        assert_eq!(named, [hash(A_HASH), newer]);
    }

    /// NO EVIDENCE, NO ASKING OF `setcode`: a transaction that carries no
    /// evidence asks the node what it asked before there was any, sent as
    /// it may be (`submit_with` with no piece; a plain `submit`). THE
    /// FAULT: the code asked for at every signing.
    #[tokio::test]
    async fn a_transaction_with_no_evidence_asks_setcode_nothing() {
        let mut shop = a_shop("evidence-none", her_key_alone, Vec::new()).await;
        shop.sends_with(7, 71, Vec::new()).await;
        let serving = a_view_asks(&mut shop.driver, &shop.plugin, &shop.view, 2, "shop", 8);
        the_plugin_submits(&mut shop.driver, &shop.plugin, serving, 72);
        let end = Instant::now() + Duration::from_secs(60);
        while shop.plugin.replies(72).is_empty() && Instant::now() < end {
            shop.driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(
            (shop.story(), shop.code_asked()),
            (asked_for(&[true, true]), Vec::<String>::new())
        );
    }

    /// AN ACCOUNT THAT HAS NO CODE TO NAME: NOTHING IS SIGNED, NOTHING IS
    /// PUSHED, NOTHING IS TRIED AGAIN. Four transactions, each with a piece
    /// that names shop, where `setcode` says of shop in turn: no code row;
    /// a row without code; code of another kind than the chain runs; and
    /// nothing at all (it does not answer). After each the node was asked
    /// for the head, the keys, the checkers and the code, once, and for
    /// nothing more. THE FAULT: a piece signed for all the same, with some
    /// hash in the place of the one that is not there.
    #[tokio::test]
    async fn evidence_whose_account_has_no_code_to_name_is_not_signed_for_and_nothing_is_tried_again(
    ) {
        let mut shop = a_shop("evidence-no-code", her_key_alone, no_code_to_name()).await;
        for at in 0..4 {
            shop.sends_with(7 + at, 71 + at, vec![a_piece("shop", 7)])
                .await;
        }
        assert_eq!(
            (shop.pushed().len(), shop.story()),
            (0, asked_with_evidence(&[false, false, false, false]))
        );
    }

    /// What `setcode` says of one account in four askings: no code row; a
    /// row without code; code of the kind 1; and no answer (status 500).
    fn no_code_to_name() -> Vec<NodeSays> {
        use crate::checker::tests::{code_row, A_HASH};
        vec![
            code_says(&[serde_json::Value::Null]),
            code_says(&[code_row(NO_CODE, 0)]),
            code_says(&[code_row(A_HASH, 1)]),
            (
                "500 Internal Server Error",
                String::new(),
                b"service unavailable".to_vec(),
            ),
        ]
    }

    /// ... AND THE PLUGIN IS TOLD WHICH IT IS: four sentences, each naming
    /// the account. THE FAULT: an account with no code row told as one
    /// whose row holds no code (the sentences are what a person has to go
    /// by: one says "deploy your checker", the other "its upload did not
    /// arrive").
    #[tokio::test]
    async fn each_way_an_account_has_no_code_to_name_is_told_in_its_own_words() {
        let mut shop = a_shop("evidence-words", her_key_alone, no_code_to_name()).await;
        let mut told = Vec::new();
        for at in 0..4 {
            told.push(
                shop.sends_with(7 + at, 71 + at, vec![a_piece("shop", 7)])
                    .await,
            );
        }
        assert_eq!(
            told,
            [
                "shop has no code on this network: no evidence names it: nothing was signed",
                "shop's code row holds no code: no evidence names it: nothing was signed",
                "shop's code is of a kind this network does not run to check a proof (vmType 1): no evidence names it: nothing was signed",
                "the code shop holds could not be read from the network (setcode: query refused (500 Internal Server Error): service unavailable): nothing was signed",
            ]
        );
    }

    /// EVIDENCE NEVER NAMES A KEY CHECKER, BY ITS CODE: TODAY'S CODE. Shop
    /// holds a copy of the code verify-r1 holds on this network (another
    /// account, the same hash: the host's list by account has shop, and
    /// the broker let the piece through by its name). The plugin is told,
    /// in words that name both accounts, and nothing is signed or pushed.
    /// THE FAULT: evidence decided by the account's name alone (an app's
    /// "proof" would be counted where an account's signature is).
    #[tokio::test]
    async fn evidence_whose_account_holds_the_code_of_a_key_checker_is_not_signed_for() {
        use crate::checker::tests::code_row;
        use crate::checkers::tests::R1_HOLDS;
        let copy = code_says(&[code_row(R1_HOLDS, 0)]);
        let mut shop = a_shop("evidence-key-code", her_key_alone, vec![copy]).await;
        let told = shop.sends_with(7, 71, vec![a_piece("shop", 7)]).await;
        assert_eq!(
            (told.as_str(), shop.pushed().len(), shop.story()),
            (
                "shop holds the code verify-r1 checks the signatures of accounts with on this network: no evidence names it: nothing was signed",
                0,
                asked_with_evidence(&[false])
            )
        );
    }

    /// ... AND THE CODE A KEY OF THE SENDER WAS STORED WITH. alice's record
    /// holds a prior owner key with another checker than any the network
    /// lists now, and shop holds that code. (What the record says beside a
    /// key is read by `ClaimChecker::of_record`, the one place that knows
    /// its form.) The plugin is told, and nothing is signed or pushed. THE
    /// FAULT: only the network's list of today looked at.
    #[tokio::test]
    async fn evidence_whose_account_holds_the_code_a_key_of_the_sender_is_stored_with_is_not_signed_for(
    ) {
        use crate::checker::tests::{code_row, hex, made_up, pair, pem, r1, record};
        let once = |key: &str| {
            vec![record(
                pair(key, "code A"),
                pair(key, "code A"),
                vec![pair(&pem(&r1(0x22)), "code B")],
            )]
        };
        let copy = code_says(&[code_row(&hex(&made_up("code B")[..]), 0)]);
        let mut shop = a_shop("evidence-stored-code", once, vec![copy]).await;
        let told = shop.sends_with(7, 71, vec![a_piece("shop", 7)]).await;
        assert_eq!(
            (told.as_str(), shop.pushed().len(), shop.story()),
            (
                "shop holds the code that checks alice's prior owner key: no evidence names it: nothing was signed",
                0,
                asked_with_evidence(&[false])
            )
        );
    }

    /// THE OPENER OF A SHARED TRANSACTION IS HANDED THE ANSWERS OF ITS OWN
    /// ACTIONS, AS THE BROKER SAID WHICH THEY ARE (gofractally/psibase#3303).
    /// Shop's plugin opens a transaction and adds an action, mall's plugin
    /// adds one while it serves shop's request, shop adds another and
    /// submits. The node applies it and its reply has what each of the
    /// three answered: shop's plugin is handed the first and the third, in
    /// that order, and not mall's between them.
    ///
    /// Through this host whole: the broker's own word on whose the actions
    /// are, kept with the transaction while the person is asked and the
    /// head is fetched, and read against the node's packed reply. (The
    /// reply is made by hand: `crate::node::tests::a_root`.)
    #[tokio::test]
    async fn the_opener_of_a_shared_transaction_is_handed_the_answers_of_its_own_actions_alone() {
        use crate::node::tests::{
            a_root, a_signing_head, applied_with, head_answer, node_playing, HEAD_LINE,
        };
        let (mut driver, shop, _one, two, home) = two_terminals("answers");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        let applied = psio::to_pssz(&applied_with(a_root(&[b"zero", b"one", b"two"])));
        let record = the_users_record(&driver);
        let (node, _, _) = node_playing(move |line, request| {
            if line == HEAD_LINE {
                head_answer(&a_signing_head())
            } else if crate::checker::tests::is_record_asked(line, request) {
                crate::checker::tests::record_answer(record.clone())
            } else if line.starts_with("POST /push_transaction") {
                (
                    "200 OK",
                    "Content-Type: application/octet-stream\r\n".to_string(),
                    applied.clone(),
                )
            } else {
                ("404 Not Found", String::new(), Vec::new())
            }
        })
        .await;
        driver.node = node;
        let action = |method: &str| vec![an_action(method, &[1, 2])];

        // Terminal 2's view of shop asks shop's plugin, which opens a
        // transaction and adds its first action.
        let serving = the_view_asks(&mut driver, &shop, &two, 2);
        shop.will_say(Envelope {
            instance: shop.instance(),
            request: 61,
            to: HOST.to_string(),
            method: "tx_open".to_string(),
            on_behalf_of: Some(serving),
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        let handle: u64 = answer_of(&shop, 61);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(serving),
            62,
            "tx_add",
            &(handle, action("credit")),
        );
        // It asks mall's plugin, which adds an action of its own while it
        // serves that request.
        shop.will_say(Envelope {
            instance: shop.instance(),
            request: 63,
            to: "mall".to_string(),
            method: "ship".to_string(),
            on_behalf_of: Some(serving),
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        let at_mall = mall.got().last().unwrap().request;
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            71,
            "tx_add",
            &(handle, action("ship")),
        );
        // Shop adds another, and submits: it crosses apps, so the person
        // at terminal 2 is asked, and says yes.
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(serving),
            64,
            "tx_add",
            &(handle, action("receipt")),
        );
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(serving),
            65,
            "tx_submit",
            &(handle,),
        );
        let end = Instant::now() + Duration::from_secs(60);
        while driver.question(2).is_none() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        driver.answer(2, Answer::Choice(0));
        // The head comes, the transaction is signed and pushed, and the
        // node's reply comes back.
        while shop.replies(65).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let (how, body) = shop.replies(65).pop().expect("shop's plugin is answered");
        let receipt: host::Applied = psio::from_pssz(&body).unwrap_or_else(|_| {
            panic!(
                "not applied, {how}: {}",
                psio::from_pssz::<String>(&body).unwrap_or_default()
            )
        });
        assert_eq!(
            receipt.answers,
            Some(vec![b"zero".to_vec(), b"two".to_vec()])
        );
    }

    fn pay() -> Vec<host::Action> {
        vec![an_action("pay", &[])]
    }

    #[tokio::test]
    async fn a_transaction_no_view_asked_for_is_refused_whole_and_one_a_view_asked_for_is_signed_as_before(
    ) {
        let (mut driver, shop, one, _two, home) = two_terminals("unasked");
        let mall = a_mall(&mut driver);
        alice_can_sign(&mut driver, &home);
        // OF ITS OWN ACCORD (an event, a timer, a sleep that ended): under a standing permission the plugin
        // keeps, which nobody would have been asked about; and plainly, which somebody would have been.
        asks_host(
            &mut driver,
            &shop,
            "shop",
            None,
            60,
            "submit_under",
            &(pay(), "kept".to_string()),
        );
        asks_host(&mut driver, &shop, "shop", None, 61, "submit", &(pay(),));
        // (Shop's view is open on both terminals, and alice never switched "Background transactions" on.)
        assert_eq!(refusal(&shop, 60), not_sent(&switched_off("shop", "alice")));
        assert_eq!(refusal(&shop, 61), not_sent(&plain_submit("shop")));
        nothing_was_signed(&driver);
        // THE SAME, WITH A VIEW'S OPEN REQUEST BEHIND IT, is signed as it was. The app's own view asked its
        // own plugin for its own action: nobody is asked.
        let serving = the_view_asks(&mut driver, &shop, &one, 1);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(serving),
            62,
            "submit",
            &(pay(),),
        );
        assert!(was_signed(&mut driver, &shop, 62));
        // Under the standing permission, for another app's view (mall's view asked mall's plugin, which asked
        // shop's): the transaction of the first refusal above, and now a view asked.
        let through = the_mall_asks_the_shop(&mut driver, &mall, &shop, 1, 5);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(through),
            63,
            "submit_under",
            &(pay(), "kept".to_string()),
        );
        assert!(was_signed(&mut driver, &shop, 63));
    }

    #[tokio::test]
    async fn with_a_broker_of_its_own_yes_given_beforehand_signs_nothing_that_no_view_asked_for() {
        // `psicl open --yes`, `psicl call --yes`: one terminal, 0, whose view is the broker's member.
        let (mut driver, shop, home) = a_driver("unasked-own", false);
        driver.broker.set_fuel_app("");
        alice_can_sign(&mut driver, &home);
        driver.terminal(0).unattended = Some(Unattended { approve: true });
        let view = Fake::default();
        driver.open_view(0, "shop", Box::new(view.clone()));
        driver.settle();
        asks_host(&mut driver, &shop, "shop", None, 60, "submit", &(pay(),));
        asks_host(
            &mut driver,
            &shop,
            "shop",
            None,
            61,
            "submit_under",
            &(pay(), "kept".to_string()),
        );
        assert_eq!(refusal(&shop, 60), not_sent(&plain_submit("shop")));
        assert_eq!(refusal(&shop, 61), not_sent(&switched_off("shop", "alice")));
        nothing_was_signed(&driver);
        // The view's own request is signed as it was.
        let serving = the_view_asks(&mut driver, &shop, &view, 0);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(serving),
            62,
            "submit",
            &(pay(),),
        );
        assert!(was_signed(&mut driver, &shop, 62));
    }

    /// The home's session file as ANOTHER PROCESS leaves it (`psicl
    /// login`, `psicl logout` in another terminal): `user` signed in, with
    /// a token and a key of their own, or nobody. Written as every writer
    /// writes it (`Session::save`, which tells the home's broker
    /// processes: here none runs unless the test started one).
    pub(crate) fn another_process_writes_the_session(home: &OwnHome, user: Option<&str>) {
        the_session_is_written(&Home(home.0.clone()), user)
    }

    /// The same, on a home by its path (for a writer on a thread of its own).
    pub(crate) fn the_session_is_written(home: &Home, user: Option<&str>) {
        crate::config::Session {
            api: Some("http://psibase.localhost:1/".to_string()),
            chain: Some("c0ffee".to_string()),
            user: user.map(str::to_string),
            token: user.map(|user| format!("the-token-of-{user}")),
            key: user.map(str::to_string),
            ..Default::default()
        }
        .save(home)
        .unwrap();
    }

    /// THE HOME'S SESSION FILE IS READ WHEN SOMEBODY HAS A REASON TO LOOK
    /// (`look_at_session`), AND NOT BY ITSELF. What it then says is found
    /// once, told the terminals once, and stays.
    ///
    /// FAULTS CAUGHT: the file read by whoever asks what was found (as it
    /// was, once a second); a file that says what it said taken for a
    /// change; what was found said again and again; a session that is
    /// over forgotten at the next look.
    #[test]
    fn the_homes_session_file_is_read_when_somebody_looks_and_what_it_says_then_is_told_once() {
        let (mut driver, _plugin, home) = a_driver("session-look", false);
        let said = |what: &str, how: &str| Some((what.to_string(), how.to_string()));
        // NOBODY SITS AT THIS PROCESS (`psicl call`): it noted no session, and a look reads nothing.
        another_process_writes_the_session(&home, Some("alice"));
        assert!(!driver.look_at_session());
        another_process_writes_the_session(&home, None);
        assert!(!driver.look_at_session());
        assert_eq!(driver.session_moved(), None);
        // SOMEBODY SITS AT IT, signed in as alice. The file says what it said: a look finds nothing.
        another_process_writes_the_session(&home, Some("alice"));
        driver.note_session();
        assert!(!driver.look_at_session());
        assert_eq!(driver.session_moved(), None);
        // ANOTHER PROCESS SIGNS THE HOME OUT. Nobody looked yet: nothing is known here, and asking what
        // was found reads nothing.
        another_process_writes_the_session(&home, None);
        assert_eq!(
            driver.session_moved(),
            None,
            "the file was read with nobody looking"
        );
        // A LOOK finds it; the terminals are told once.
        assert!(driver.look_at_session());
        assert_eq!(
            driver.session_moved(),
            said(
                "this home is now signed out (changed in another terminal)",
                "signed out"
            )
        );
        assert_eq!(driver.session_moved(), None, "said again");
        // IT STAYS, whatever the file says later: the session this process began with is over.
        another_process_writes_the_session(&home, Some("alice"));
        assert!(driver.look_at_session());
        assert_eq!(driver.session_moved(), None);

        // What is found, by what the file says then. (A session noted anew each time.)
        let mut found = |before: Option<&str>, key: Option<&str>, now: Option<&str>| {
            another_process_writes_the_session(&home, before);
            (driver.session_over, driver.session_over_said) = (None, false);
            driver.note_session();
            another_process_writes_the_session(&home, now);
            if let Some(key) = key {
                // (The same account, signed in again with another key of the vault.)
                let home = Home(home.0.clone());
                let mut session = crate::config::Session::load(&home);
                session.key = Some(key.to_string());
                session.save(&home).unwrap();
            }
            assert!(driver.look_at_session());
            driver.session_moved()
        };
        assert_eq!(
            found(Some("alice"), None, Some("bob")),
            said(
                "this home is now signed in as bob (changed in another terminal)",
                "as bob"
            )
        );
        assert_eq!(
            found(None, None, Some("bob")),
            said(
                "this home is now signed in as bob (changed in another terminal)",
                "as bob"
            )
        );
        assert_eq!(
            found(Some("alice"), Some("another"), Some("alice")),
            said(
                "alice signed in again on this home with another key (in another terminal)",
                "as alice"
            )
        );
    }

    /// NOTHING IS SIGNED FOR A SESSION THAT ANOTHER PROCESS ENDED. A
    /// terminal with a broker of its own is told of it by nobody; where
    /// its transaction reaches the key, the home's session file is read
    /// first, and the key of who WAS signed in is not used. Its terminal
    /// is told what the home says now.
    ///
    /// FAULTS CAUGHT: no look where the key is reached; a look whose
    /// finding the transaction goes on after; a session that is over
    /// signing its next transaction.
    #[tokio::test]
    async fn a_transaction_that_reaches_the_key_after_another_process_signed_the_home_out_is_not_signed(
    ) {
        // `psicl open --private`: one terminal, 0, whose view is the broker's member.
        let (mut driver, shop, home) = a_driver("session-send", false);
        driver.broker.set_fuel_app("");
        another_process_writes_the_session(&home, Some("alice"));
        driver.note_session();
        alice_can_sign(&mut driver, &home);
        let view = Fake::default();
        driver.open_view(0, "shop", Box::new(view.clone()));
        driver.settle();
        let sends = |driver: &mut Driver, number: u64| {
            let serving = a_view_asks(driver, &shop, &view, 0, "shop", number);
            asks_host(
                driver,
                &shop,
                "shop",
                Some(serving),
                number,
                "submit",
                &(pay(),),
            );
        };
        // AS LONG AS THE HOME SAYS ALICE, her view's transaction is signed as ever.
        sends(&mut driver, 62);
        assert!(was_signed(&mut driver, &shop, 62));
        assert_eq!(driver.session_moved(), None);
        // ANOTHER PROCESS SIGNS THE HOME OUT. No key is pressed here. The view's next transaction is
        // refused where it reaches the key, in the words of what the home says now.
        another_process_writes_the_session(&home, None);
        let over = "host: this home is now signed out (changed in another terminal): nothing is signed for the session that is over";
        sends(&mut driver, 63);
        // (The key is reached when the node's head has come: the home is looked at then.)
        assert!(!was_signed(&mut driver, &shop, 63));
        assert_eq!(refusal(&shop, 63), over);
        // Its terminal is told, at its next turn.
        assert_eq!(
            driver.session_moved(),
            Some((
                "this home is now signed out (changed in another terminal)".to_string(),
                "signed out".to_string()
            ))
        );
        // AND NO LATER ONE IS SIGNED, whatever the home says by then (alice signed in again elsewhere:
        // that is another session, with another token).
        another_process_writes_the_session(&home, Some("alice"));
        sends(&mut driver, 64);
        assert!(!was_signed(&mut driver, &shop, 64));
        assert_eq!(refusal(&shop, 64), over);
    }

    #[tokio::test]
    async fn a_transaction_that_waited_while_its_terminal_left_is_not_signed_for_nobody() {
        // A shared transaction that needs no question (shop's plugin said the user allowed its action) waits
        // for the fuel app's plugin; terminal 1, whose view asked for it, leaves meanwhile. The broker hands
        // it out with the view's request it was stamped with: this process's own record says that is over.
        let (mut driver, shop, _one, _two, home) = two_terminals("unasked-left");
        let mall = a_mall(&mut driver);
        let fuel = Fake::default();
        assert!(driver.broker.add_plugin("bank", Box::new(fuel.clone())));
        driver.broker.set_fuel_app("bank");
        driver.settle();
        alice_can_sign(&mut driver, &home);
        let at_shop = the_mall_asks_the_shop(&mut driver, &mall, &shop, 1, 5);
        let at_mall = mall
            .got()
            .iter()
            .rev()
            .find(|e| e.method == "checkout")
            .unwrap()
            .request;
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            10,
            "tx_open",
            &(),
        );
        let handle: u64 = answer_of(&mall, 10);
        let receive = vec![an_action("receive", &[])];
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            11,
            "tx_add",
            &(handle, receive),
        );
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            12,
            "tx_add_allowed",
            &(handle, pay(), host::Allowed::Once as u8),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            13,
            "tx_submit",
            &(handle,),
        );
        // It waits for the fuel app's plugin: nothing is handed out yet.
        let top_up = fuel
            .got()
            .iter()
            .rev()
            .find(|e| e.method == psibase_broker::broker::TOP_UP)
            .expect("the fuel app's plugin is asked")
            .request;
        assert!(mall.replies(13).is_empty());
        driver.detach(1);
        fuel.will_say(Envelope {
            instance: fuel.instance(),
            in_reply_to: Some(top_up),
            method: OK.to_string(),
            ..Envelope::default()
        });
        driver.broker.notify("bank", "poke", vec![]);
        driver.settle();
        assert_eq!(refusal(&mall, 13), NO_LONGER_OPEN);
        nothing_was_signed(&driver);
    }

    /// The broker's number of the one request `seat`'s views have open (a host call's `root`).
    fn open_request_of(driver: &Driver, seat: SeatId) -> u64 {
        let views = driver.views.as_ref().expect("a broker process");
        let open: Vec<u64> = (1..10_000)
            .filter(|number| views.seat_of(*number) == Some(seat))
            .collect();
        assert_eq!(open.len(), 1, "terminal {seat} has one open request");
        open[0]
    }

    /// A `submit` host call of `app`'s plugin as the broker stamps one: no view asked its plugin (`asker`),
    /// `root` at its root, not to be confirmed, under nothing.
    fn a_submit_of(app: &str, root: u64) -> HostCall {
        HostCall {
            id: 9_000,
            from: app.to_string(),
            app: app.to_string(),
            kind: Kind::Plugin,
            origin: app.to_string(),
            root,
            asker: Asker::Nobody,
            method: psibase_broker::broker::SUBMIT.to_string(),
            body: Vec::new(),
            notification: false,
            confirm: false,
            under: None,
            joined: Vec::new(),
            fuel: 0,
        }
    }

    fn actions_of(services: &[&str]) -> Vec<TxAction> {
        services
            .iter()
            .map(|service| TxAction {
                service: number(service),
                method: a_method("pay"),
                data: vec![],
            })
            .collect()
    }

    /// THE RECORD THE BROKER MAKES OF `call` (a `SubmitCall`, the call's body): each member from the call's
    /// own field, as the broker's `submit_call` makes it, with every app by its number. The transaction: one
    /// action of each of `services`, and `evidence`, each piece attached by the call's own app. `words`: what
    /// it was sent under, where it was sent with `submit_under`.
    fn the_record_of(
        call: &HostCall,
        services: &[&str],
        evidence: Vec<Evidence>,
        words: Option<&str>,
    ) -> SubmitCall {
        let app = number(&call.app);
        SubmitCall {
            // (The number kept for the module that asked: its app's, for a view as for a plugin.)
            from: number(call.from.strip_suffix("/view").unwrap_or(&call.from)),
            app,
            origin: number(&call.origin),
            root: call.root,
            fuel: call.fuel,
            own_view: call.asker == Asker::OwnView,
            confirm: call.confirm,
            joined: call.joined.clone(),
            submit: Submit {
                actions: actions_of(services),
                evidence_by: Some(vec![app; evidence.len()]).filter(|by| !by.is_empty()),
                evidence: Some(evidence).filter(|evidence| !evidence.is_empty()),
                own: None,
            },
            permission: words.map(str::to_string),
            under: call.under,
        }
    }

    /// What `submit` makes of `call` with one action of each of `services`: "taken", or its refusal.
    fn tried(driver: &mut Driver, call: HostCall, services: &[&str]) -> String {
        let said = the_record_of(&call, services, Vec::new(), None);
        tried_as(driver, call, said)
    }

    /// What `submit` makes of `call` handed with the record `said`: "taken", or its refusal.
    fn tried_as(driver: &mut Driver, call: HostCall, said: SubmitCall) -> String {
        match driver.submit(call, said) {
            Ok(()) => "taken".to_string(),
            Err(error) => format!("{error:#}"),
        }
    }

    #[tokio::test]
    async fn which_view_asked_is_this_hosts_own_finding_on_whatever_the_broker_hands_out() {
        // `submit` is handed calls here as the broker makes them, and as it does not: the rule is kept on
        // the fields, not on what today's broker happens to send.
        let (mut driver, shop, one, _two, home) = two_terminals("unasked-fields");
        alice_can_sign(&mut driver, &home);
        let a_submit = |root: u64| a_submit_of("shop", root);
        // NO VIEW'S REQUEST AT THE ROOT, in every shape a transaction is not asked about in, and in the one
        // it is: each is refused in the words it always was, and then with the condition of sending in the
        // background that it fails first (nobody switched that on here, and none comes to the switch).
        let shapes = [
            (
                "under a standing permission, with no words",
                HostCall {
                    under: Some(number("shop")),
                    ..a_submit(0)
                },
                "the words it is sent under: no words".to_string(),
            ),
            (
                "its own app's, nobody asked",
                a_submit(0),
                "it is not shop's own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under`".to_string(),
            ),
            (
                "allowed by the plugins that joined",
                HostCall {
                    joined: vec![Joined {
                        service: number("mall"),
                        how: host::Allowed::Once as u8,
                    }],
                    ..a_submit(0)
                },
                "a transaction several apps' plugins built is not sent in the background".to_string(),
            ),
            (
                "to be confirmed",
                HostCall {
                    confirm: true,
                    ..a_submit(0)
                },
                plain_submit("shop"),
            ),
        ];
        for (shape, call, why) in shapes {
            assert_eq!(
                tried(&mut driver, call, &["shop"]),
                not_sent(&why),
                "{shape}"
            );
        }
        nothing_was_signed(&driver);
        // (What `view_that_asked` itself says of a transaction with no request at its root is what every such
        // refusal begins with: the two are one text.)
        assert_eq!(
            driver
                .view_that_asked(0, number("shop"))
                .map_err(|why| format!("host: {why}: x")),
            Err(crate::background::not_in_background("x"))
        );
        // A REQUEST OF A VIEW, by this process's own record. One it never made; one of a view of another
        // app than the transaction is said to start at: refused.
        the_view_asks(&mut driver, &shop, &one, 1);
        let root = open_request_of(&driver, 1);
        assert_eq!(
            tried(&mut driver, a_submit(root + 1_000), &["shop"]),
            NO_LONGER_OPEN
        );
        assert_eq!(
            tried(
                &mut driver,
                HostCall {
                    origin: "mall".to_string(),
                    ..a_submit(root)
                },
                &["shop"]
            ),
            "host: a view of shop asked, and the transaction is said to start at mall"
        );
        nothing_was_signed(&driver);
        // The view's open request itself: taken, and it goes to the key, and from there to the head.
        assert_eq!(tried(&mut driver, a_submit(root), &["shop"]), "taken");
        assert!(the_head_comes(&mut driver));
        // And no longer once its terminal has left.
        driver.detach(1);
        assert_eq!(
            tried(&mut driver, a_submit(root), &["shop"]),
            NO_LONGER_OPEN
        );
        nothing_was_signed(&driver);
    }

    /// A TRANSACTION'S EVIDENCE IS CHECKED ONCE MORE BY THIS HOST, ON THE
    /// RECORD IT IS HANDED. The broker refuses each of these before it
    /// hands a transaction out, so the records are handed here as no broker
    /// makes them: a piece that names a key verifier; evidence on a
    /// transaction the user would be asked about (the record's `confirm`,
    /// whatever the call beside it says); a piece with nobody said to have
    /// attached it; and two pieces with one attacher said. Each is refused
    /// in this host's own words. The record a broker does make of the same
    /// send (one piece, attached by the app's own plugin, nobody asked) is
    /// taken.
    #[tokio::test]
    async fn the_evidence_of_a_record_is_checked_by_this_host_whatever_a_broker_let_through() {
        let (mut driver, shop, one, _two, home) = two_terminals("evidence-once-more");
        alice_can_sign(&mut driver, &home);
        the_view_asks(&mut driver, &shop, &one, 1);
        let root = open_request_of(&driver, 1);
        let record = |evidence: Vec<Evidence>| {
            the_record_of(&a_submit_of("shop", root), &["shop"], evidence, None)
        };
        let own = record(vec![a_piece("verify-shp", 1)]);
        let handed = [
            record(vec![a_piece("verify-k1", 1)]),
            SubmitCall {
                confirm: true,
                ..own.clone()
            },
            SubmitCall {
                submit: Submit {
                    evidence_by: None,
                    ..own.submit.clone()
                },
                ..own.clone()
            },
            SubmitCall {
                submit: Submit {
                    evidence_by: Some(vec![number("shop")]),
                    ..record(vec![a_piece("verify-shp", 1), a_piece("verify-shp", 3)]).submit
                },
                ..own.clone()
            },
            own,
        ];
        // (One comparison of the five: a fault in one check does not hide
        // what became of the others.)
        assert_eq!(
            handed.map(|said| tried_as(&mut driver, a_submit_of("shop", root), said)),
            [
                "verify-k1 checks the signatures of accounts: no evidence names it",
                "a transaction with evidence is one app's own",
                "a transaction's evidence says who attached each piece",
                "a transaction's evidence says who attached each piece",
                "taken",
            ]
        );
    }

    /// THE NAMES BESIDE A RECORD ARE THE RECORD'S NUMBERS, OR NOTHING IS
    /// SIGNED. This host keeps things by an app's name and decides by them
    /// (which view is open, the background switch, the question's first
    /// line, whose the waiting transaction is), so a call whose `app` or
    /// whose `origin` names another app than the record beside it holds is
    /// refused, in the words the browser's host says it in. No broker makes
    /// such a pair: they are handed here. The call and the record that
    /// agree are taken.
    #[tokio::test]
    async fn a_call_that_names_another_app_than_its_record_does_is_refused_and_one_that_agrees_is_taken(
    ) {
        let (mut driver, shop, one, _two, home) = two_terminals("names-beside-record");
        alice_can_sign(&mut driver, &home);
        the_view_asks(&mut driver, &shop, &one, 1);
        let root = open_request_of(&driver, 1);
        let agrees = the_record_of(&a_submit_of("shop", root), &["shop"], Vec::new(), None);
        let handed = [
            SubmitCall {
                app: number("mall"),
                ..agrees.clone()
            },
            SubmitCall {
                origin: number("mall"),
                ..agrees.clone()
            },
            agrees,
        ];
        let another = "submit: the call names another app than its record does";
        // (One comparison of the three: a fault in one half of the check
        // does not hide what became of the other.)
        assert_eq!(
            handed.map(|said| tried_as(&mut driver, a_submit_of("shop", root), said)),
            [another, another, "taken"]
        );
    }

    // -----------------------------------------------------------------
    // Sending in the background (`Driver::in_background`, `background`,
    // `background_ask`, `wake_at`; packages/user/Supervisor/BACKGROUND-SEND.md).
    // The cases of the browser host's host-background.test.ts, where they
    // apply to a terminal. Nothing waits on a clock but the one test that
    // is about the run's own timer.

    const EX: &str = "exchange1";
    const WORDS: &str = "cancel order 7 at its time";
    const REASON: &str = "Cancel your orders when they expire";

    /// The switches of the driver's user on its network.
    fn switches(driver: &Driver) -> crate::background::Switches {
        crate::background::Switches::of(&driver.home, &driver.chain, &driver.user)
    }

    /// The rows that are kept: (app, on, reason).
    fn kept(driver: &Driver) -> Vec<(String, bool, String)> {
        switches(driver)
            .list()
            .into_iter()
            .map(|row| (row.app, row.on, row.reason))
            .collect()
    }

    /// `user`'s broker process with exchange1's plugin and no terminal yet.
    /// (No fuel app: the broker asks no plugin for a refill before it hands
    /// a transaction out.)
    fn an_exchange_of(name: &str, user: &str) -> (Driver, Fake, OwnHome) {
        let (mut driver, plugin, home) = a_driver_of(name, true, user, EX);
        driver.broker.set_fuel_app("");
        (driver, plugin, home)
    }

    /// alice7's broker process with exchange1's plugin, two terminals
    /// attached, and exchange1's VIEW OPEN AT TERMINAL 1 and at no other.
    fn an_exchange(name: &str) -> (Driver, Fake, Fake, OwnHome) {
        let (mut driver, plugin, home) = an_exchange_of(name, "alice7");
        let view = Fake::default();
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, EX, Box::new(view.clone()));
        driver.settle();
        (driver, plugin, view, home)
    }

    /// Exchange1's plugin sends one action of its own OF ITS OWN ACCORD (it
    /// serves no request), by `submit_under` with `words`, as its request
    /// `number`.
    fn sends_unasked(driver: &mut Driver, plugin: &Fake, number: u64, words: &str) {
        asks_host(
            driver,
            plugin,
            EX,
            None,
            number,
            "submit_under",
            &(pay(), words.to_string()),
        );
    }

    /// A `submit` as the broker hands out one that `app`'s plugin sent by
    /// `submit_under` of its own accord: no request at its root, under the
    /// plugin's own app.
    fn sent_under(app: &str) -> HostCall {
        HostCall {
            under: Some(number(app)),
            ..a_submit_of(app, 0)
        }
    }

    #[tokio::test]
    async fn a_transaction_no_view_asked_for_is_sent_in_the_background_when_the_switch_is_on_and_the_apps_view_is_open(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-sent");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
    }

    #[tokio::test]
    async fn refused_the_switch_is_off_and_it_is_read_at_each_send() {
        let (mut driver, ex, _view, home) = an_exchange("bg-off");
        alice_can_sign(&mut driver, &home);
        let off = not_sent(&switched_off(EX, "alice7"));
        // Never asked.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), off);
        // Asked, and not allowed: a row is not a yes.
        switches(&driver).set(EX, false, Some(REASON), 1).unwrap();
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert_eq!(refusal(&ex, 61), off);
        nothing_was_signed(&driver);
        // Read at each send: on, sent; switched off, the next is refused.
        switches(&driver).set(EX, true, None, 2).unwrap();
        sends_unasked(&mut driver, &ex, 62, WORDS);
        assert!(was_signed(&mut driver, &ex, 62));
        switches(&driver).set(EX, false, None, 3).unwrap();
        sends_unasked(&mut driver, &ex, 63, WORDS);
        assert_eq!(refusal(&ex, 63), off);
        nothing_was_signed(&driver);
    }

    #[tokio::test]
    async fn refused_the_switch_is_another_accounts_another_apps_or_another_networks() {
        // Who is signed in now is not who allowed it.
        let (mut driver, ex, home) = an_exchange_of("bg-whose", "bob8");
        alice_can_sign(&mut driver, &home);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, EX, Box::new(Fake::default()));
        driver.settle();
        let on = |chain: &str, user: &str, app: &str| {
            crate::background::Switches::of(&driver.home, chain, user)
                .set(app, true, Some(REASON), 1)
                .unwrap()
        };
        on("c0ffee", "alice7", EX);
        on("c0ffee", "bob8", "chat2");
        on("beef", "bob8", EX);
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), not_sent(&switched_off(EX, "bob8")));
        nothing_was_signed(&driver);
        // Nobody is signed in: there is nobody whose switch it could be, whatever a file says.
        let (mut nobody, _nex, _nobodys) = an_exchange_of("bg-whose-nobody", "");
        nobody.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        nobody.open_view(1, EX, Box::new(Fake::default()));
        nobody.settle();
        switches(&nobody).set(EX, true, Some(REASON), 1).unwrap();
        assert_eq!(
            judged(&nobody, &sent_under(EX), &[EX]),
            Err("nobody is signed in".to_string())
        );
    }

    /// Exchange1's plugin sends in the background: the node is asked for
    /// the head, once, and the transaction waits for it. Its number in the
    /// broker.
    #[track_caller]
    fn sends_and_waits_for_the_head(driver: &mut Driver, plugin: &Fake, number: u64) -> u64 {
        sends_unasked(driver, plugin, number, WORDS);
        assert_eq!(std::mem::take(&mut driver.heads_asked), 1);
        assert_eq!(driver.waiting.len(), 1, "it waits for the chain's head");
        *driver.waiting.keys().next().unwrap()
    }

    #[tokio::test]
    async fn refused_where_the_key_is_reached_if_the_switch_went_off_or_the_view_closed_while_it_waited(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-again");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        let head = |driver: &mut Driver, id: u64| {
            let result = the_node_gives(driver);
            driver.handle(Msg::SigningHead { id, result });
            driver.settle();
        };
        // With nothing changed meanwhile it is signed: nothing waits, and the plugin has no refusal.
        let id = sends_and_waits_for_the_head(&mut driver, &ex, 60);
        head(&mut driver, id);
        assert!(driver.waiting.is_empty() && ex.replies(60).is_empty());
        // The switch is turned off while it waits: read again, it is refused.
        let id = sends_and_waits_for_the_head(&mut driver, &ex, 61);
        switches(&driver).set(EX, false, None, 2).unwrap();
        head(&mut driver, id);
        assert_eq!(refusal(&ex, 61), not_sent(&switched_off(EX, "alice7")));
        // The terminal that had the app's view leaves while it waits.
        switches(&driver).set(EX, true, None, 3).unwrap();
        let id = sends_and_waits_for_the_head(&mut driver, &ex, 62);
        driver.detach(1);
        head(&mut driver, id);
        assert_eq!(refusal(&ex, 62), not_sent("no view of exchange1 is open"));
    }

    #[tokio::test]
    async fn refused_no_view_of_the_app_is_open_at_a_terminal_of_this_run() {
        let (mut driver, ex, home) = an_exchange_of("bg-view", "alice7");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        let none = not_sent("no view of exchange1 is open");
        // No terminal is attached.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), none);
        // Two are, and another app's view is open on one: that is not a view of exchange1.
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, "chat2", Box::new(Fake::default()));
        driver.settle();
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert_eq!(refusal(&ex, 61), none);
        nothing_was_signed(&driver);
        // Its view is opened at terminal 2: sent.
        driver.open_view(2, EX, Box::new(Fake::default()));
        driver.settle();
        sends_unasked(&mut driver, &ex, 62, WORDS);
        assert!(was_signed(&mut driver, &ex, 62));
        // That terminal leaves: none again.
        driver.detach(2);
        sends_unasked(&mut driver, &ex, 63, WORDS);
        assert_eq!(refusal(&ex, 63), none);
        nothing_was_signed(&driver);
    }

    #[tokio::test]
    async fn a_background_transaction_is_the_terminals_that_has_the_apps_view_open_and_nobody_is_asked_for_the_key(
    ) {
        // The key is LOCKED. Terminal 1 gave its passphrase beforehand, and exchange1's view is open at
        // terminal 2, which gave none: the transaction is terminal 2's, so what terminal 1 gave is not used;
        // and nobody is asked for the passphrase of a transaction nobody asked for.
        let (mut driver, ex, home) = an_exchange_of("bg-seat", "alice7");
        has_a_locked_key(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        driver.attach(
            1,
            None,
            Some("a passphrase".to_string()),
            crate::keep::Kept::Nothing,
            0,
        );
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(2, EX, Box::new(Fake::default()));
        driver.settle();
        assert_eq!(judged(&driver, &sent_under(EX), &[EX]), Ok(2));
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(
            driver.question(2).is_none(),
            "nobody is asked for the passphrase"
        );
        assert!(
            !driver.vault.is_unlocked("alice7"),
            "another terminal's passphrase opened the key"
        );
        assert_eq!(
            refusal(&ex, 60),
            not_sent("the key is locked: its passphrase is not asked for in the background")
        );
        nothing_was_signed(&driver);
        // The view is open at terminal 1 alone: the transaction is that terminal's, and what its person gave
        // beforehand opens the key, as for that terminal's own transaction.
        driver.detach(2);
        driver.open_view(1, EX, Box::new(Fake::default()));
        driver.settle();
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert!(was_signed(&mut driver, &ex, 61));
    }

    #[tokio::test]
    async fn with_a_broker_of_its_own_the_view_is_the_brokers_member_or_the_command_that_stands_in_for_it(
    ) {
        let own = |name: &str| {
            let (mut driver, ex, home) = a_driver_of(name, false, "alice7", EX);
            driver.broker.set_fuel_app("");
            alice_can_sign(&mut driver, &home);
            switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
            (driver, ex, home)
        };
        // `psicl open --yes`, with no view of exchange1 opened: `--yes` is not what sends anything.
        let (mut driver, ex, _home) = own("bg-own");
        driver.terminal(0).unattended = Some(Unattended { approve: true });
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), not_sent("no view of exchange1 is open"));
        nothing_was_signed(&driver);
        // `psicl exchange1 <command>`, `psicl call`, `psicl session`: the run stands in for the app's view
        // for as long as it lasts. The switch alone decides: it is sent without `--yes`...
        driver.terminal(0).unattended = Some(Unattended { approve: false });
        driver.stand_in(EX);
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert!(was_signed(&mut driver, &ex, 61));
        // ...and with `--yes` and the switch off it is not.
        driver.terminal(0).unattended = Some(Unattended { approve: true });
        switches(&driver).set(EX, false, None, 2).unwrap();
        sends_unasked(&mut driver, &ex, 62, WORDS);
        assert_eq!(refusal(&ex, 62), not_sent(&switched_off(EX, "alice7")));
        nothing_was_signed(&driver);
        // A terminal with the app's view open, the broker's member.
        let (mut driver, ex, _home) = own("bg-own-view");
        driver.open_view(0, EX, Box::new(Fake::default()));
        driver.settle();
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
        // (Its one terminal gone, nothing is anybody's here: none again.)
        driver.detach(0);
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert_eq!(refusal(&ex, 61), not_sent("no view of exchange1 is open"));
    }

    #[tokio::test]
    async fn refused_no_words_blank_too_long_or_not_plain_and_at_the_limit_it_is_sent() {
        let (mut driver, ex, _view, home) = an_exchange("bg-words");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        let long = "w".repeat(121);
        for (number, words, fault) in [
            (59, "", "no words"),
            (60, "   ", "no words"),
            (61, long.as_str(), "more than 120 characters"),
            (
                62,
                "cancel\norder",
                "not plain text (one line, no control characters)",
            ),
        ] {
            sends_unasked(&mut driver, &ex, number, words);
            assert_eq!(
                refusal(&ex, number),
                not_sent(&format!("the words it is sent under: {fault}")),
            );
        }
        // No words at all (what the broker hands out for a call it has no words of).
        assert_eq!(
            driver.in_background(
                &sent_under(EX),
                &the_record_of(&sent_under(EX), &[EX], Vec::new(), None)
            ),
            Err("the words it is sent under: no words".to_string())
        );
        sends_unasked(&mut driver, &ex, 63, &"w".repeat(120));
        assert!(was_signed(&mut driver, &ex, 63));
    }

    /// What the rule makes of `call` with one action of each of `services`,
    /// sent under [`WORDS`]: the terminal it is signed for, or which
    /// condition failed.
    fn judged(
        driver: &Driver,
        call: &HostCall,
        services: &[&str],
    ) -> std::result::Result<SeatId, String> {
        driver.in_background(
            call,
            &the_record_of(call, services, Vec::new(), Some(WORDS)),
        )
    }

    #[tokio::test]
    async fn refused_the_broker_put_a_fuel_prefix_on_it_whatever_the_switch_says() {
        let (mut driver, _ex, _view, home) = an_exchange("bg-fuel");
        alice_can_sign(&mut driver, &home);
        let with_fuel = |fuel: u32| HostCall {
            fuel,
            ..sent_under(EX)
        };
        let needs_fuel = "it needs fuel: a refill is not bought in the background";
        // (As the broker hands it out: the fuel app's actions first, counted in `fuel`.) The switch is on,
        // the view open, the words there: with no prefix it would be sent.
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        assert_eq!(judged(&driver, &with_fuel(0), &[EX]), Ok(1));
        assert_eq!(
            judged(&driver, &with_fuel(2), &["tokens", "bank", EX]),
            Err(needs_fuel.to_string())
        );
        assert_eq!(
            judged(&driver, &with_fuel(1), &["bank", EX]),
            Err(needs_fuel.to_string())
        );
        // Said from the broker's count alone, before the switch is read: with the switch off it is still
        // what the plugin is told.
        switches(&driver).set(EX, false, None, 2).unwrap();
        assert_eq!(
            tried(&mut driver, with_fuel(2), &["tokens", "bank", EX]),
            not_sent(needs_fuel)
        );
    }

    #[tokio::test]
    async fn refused_evidence_a_plain_submit_a_joined_service_and_what_is_not_the_apps_own_plugins_of_its_own_accord(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-fields");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        // As the broker says it of a `submit_under` of the plugin's own accord it is sent, for the terminal
        // that has the view open; with any ONE thing otherwise, it is not.
        assert_eq!(judged(&driver, &sent_under(EX), &[EX]), Ok(1));
        let alone = "it is not exchange1's own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under`";
        let cases = [
            (
                HostCall {
                    confirm: true,
                    ..sent_under(EX)
                },
                plain_submit(EX),
            ),
            (
                HostCall {
                    joined: vec![Joined {
                        service: number("tokens"),
                        how: host::Allowed::Standing as u8,
                    }],
                    ..sent_under(EX)
                },
                "a transaction several apps' plugins built is not sent in the background"
                    .to_string(),
            ),
            (a_submit_of(EX, 0), alone.to_string()),
            (
                HostCall {
                    under: Some(number("chat2")),
                    ..sent_under(EX)
                },
                alone.to_string(),
            ),
            (
                HostCall {
                    origin: "chat2".to_string(),
                    ..sent_under(EX)
                },
                "chat2 started this: in the background an app sends only what its own plugin started"
                    .to_string(),
            ),
            (
                HostCall {
                    from: "exchange1/view".to_string(),
                    ..sent_under(EX)
                },
                "exchange1 started this: in the background an app sends only what its own plugin started"
                    .to_string(),
            ),
        ];
        let proof = vec![Evidence {
            verify_service: number(EX),
            claim: vec![1],
            proof: vec![2],
        }];
        let with_evidence = the_record_of(&sent_under(EX), &[EX], proof, Some(WORDS));
        // (One comparison of them all: a fault in one condition does not
        // hide what became of the others.)
        let (calls, whys): (Vec<HostCall>, Vec<String>) = cases.into_iter().unzip();
        assert_eq!(
            (
                calls
                    .iter()
                    .map(|call| judged(&driver, call, &[EX]))
                    .collect::<Vec<_>>(),
                driver.in_background(&sent_under(EX), &with_evidence),
            ),
            (
                whys.into_iter().map(Err).collect::<Vec<_>>(),
                Err("a transaction with evidence is not sent in the background".to_string()),
            )
        );
        // Through the broker and `submit`: a plain `submit` of the plugin's own accord; and evidence.
        asks_host(&mut driver, &ex, EX, None, 60, "submit", &(pay(),));
        assert_eq!(refusal(&ex, 60), not_sent(&plain_submit(EX)));
        assert_eq!(
            driver
                .submit(sent_under(EX), with_evidence)
                .map_err(|error| format!("{error:#}")),
            Err(not_sent(
                "a transaction with evidence is not sent in the background"
            ))
        );
    }

    #[tokio::test]
    async fn refused_an_action_of_another_service_and_an_account_control_service_whatever_its_switch_says(
    ) {
        let (mut driver, _ex, _view, _home) = an_exchange("bg-services");
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        assert_eq!(judged(&driver, &sent_under(EX), &[EX, EX]), Ok(1));
        for services in [["tokens", EX], [EX, "tokens"]] {
            assert_eq!(
                judged(&driver, &sent_under(EX), &services),
                Err(
                    "an action of another service is not sent in the background for exchange1"
                        .to_string()
                )
            );
        }
        // An account-control service, though its switch were on and its view open.
        for app in ["accounts", "auth-sig", "staged-tx"] {
            switches(&driver).set(app, true, Some(REASON), 1).unwrap();
            driver.open_view(1, app, Box::new(Fake::default()));
            driver.settle();
            assert_eq!(
                judged(&driver, &sent_under(app), &[app]),
                Err(format!("an action of {app} is sent from its own view with the person there, never in the background"))
            );
        }
    }

    #[tokio::test]
    async fn a_transaction_a_view_asked_for_is_as_it_was_whatever_the_switch_says() {
        for (name, on) in [("never", None), ("off", Some(false)), ("on", Some(true))] {
            let (mut driver, ex, view, home) = an_exchange(&format!("bg-asked-{name}"));
            alice_can_sign(&mut driver, &home);
            if let Some(on) = on {
                switches(&driver).set(EX, on, Some(REASON), 1).unwrap();
            }
            let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
            asks_host(&mut driver, &ex, EX, Some(serving), 60, "submit", &(pay(),));
            assert!(was_signed(&mut driver, &ex, 60), "{name}");
        }
    }

    // ---------------------------- what a command's run knows of its sends
    //
    // The record of the transactions that were sent while a command ran
    // (`SentMeanwhile`), and what is made of it (`Known`). What reaches
    // the record at a node is the tests' in `renewal.rs`.

    /// WHAT IS KNOWN OF THE TRANSACTIONS IN THE RECORD, step by step.
    /// One whose sending was asked for and that was not pushed is not
    /// sent: nothing is known of it. PUSHED AND NOT ANSWERED, its outcome
    /// is not known. Answered as applied it is among the applied, with
    /// its block and whose it is, and not unknown any more. Answered with
    /// NO WORD of what became of it, its outcome stays not known.
    /// Answered as NOT APPLIED it is neither. An answer for one that is
    /// not in the record, and a second answer for one that has its own,
    /// change nothing. HOW MANY THE COMMAND SENT ITSELF grows with each
    /// of its own that is pushed, whatever becomes of it, and with no
    /// other: not with one a plugin sent of its own accord, not with one
    /// that is not in the record.
    /// THE FAULTS: one that is pushed and not answered not counted; one
    /// with no word not counted; one known not to be applied counted as
    /// not known; an answer taken for one that was never pushed here; and
    /// every push counted as one the command sent.
    #[test]
    fn what_is_known_of_the_sent_is_what_was_applied_and_what_has_no_word_or_no_answer() {
        let shops = || Whose::OwnAccord("shop".to_string());
        let mut sent = SentMeanwhile::default();
        let mut known = Vec::new();
        sent.asked(1, Whose::TheCommands);
        sent.asked(2, shops());
        sent.asked(3, Whose::TheCommands);
        sent.asked(4, Whose::TheCommands);
        known.push(sent.known());
        sent.pushed(1);
        known.push(sent.known());
        sent.ended(1, Some(70), false);
        known.push(sent.known());
        sent.pushed(2);
        sent.ended(2, None, true);
        known.push(sent.known());
        sent.pushed(3);
        sent.ended(3, None, false);
        known.push(sent.known());
        sent.pushed(4);
        known.push(sent.known());
        // (Not in the record; and one that has its answer.)
        sent.pushed(9);
        sent.ended(9, Some(71), false);
        sent.ended(1, Some(72), false);
        known.push(sent.known());
        let applied = vec![(70, Whose::TheCommands)];
        let with = |applied: &[(u32, Whose)], not_known, sent| Known {
            applied: applied.to_vec(),
            not_known,
            sent,
        };
        assert_eq!(
            known,
            [
                with(&[], 0, 0),
                with(&[], 1, 1),
                with(&applied, 0, 1),
                with(&applied, 1, 1),
                with(&applied, 1, 2),
                with(&applied, 2, 3),
                with(&applied, 2, 3)
            ]
        );
    }

    /// WHAT AN END AT THE HOLD SAYS OF THE TRANSACTIONS, BY HOW MANY WENT.
    /// Nothing where none was applied and no outcome is unknown. "The
    /// transaction this command sent" ONLY WHERE IT SENT ONE; where it
    /// sent several, how many of how many were applied. Of an app's own
    /// accord: one, or how many. An outcome that is not known: of one,
    /// or of how many.
    /// THE FAULTS: "the transaction" said where the command sent two;
    /// several of an app's own said as one; several unknown outcomes said
    /// as one.
    #[test]
    fn an_end_at_the_hold_says_how_many_of_the_transactions_that_went_were_applied() {
        let own = |block| (block, Whose::TheCommands);
        let shops = |block| (block, Whose::OwnAccord("shop".to_string()));
        let said = |applied: &[(u32, Whose)], not_known, sent| {
            let known = Known {
                applied: applied.to_vec(),
                not_known,
                sent,
            };
            known.said_at_the_hold()
        };
        assert_eq!(
            [
                said(&[], 0, 2),
                said(&[own(70)], 0, 1),
                said(&[own(70)], 0, 2),
                said(&[own(70), shops(71), own(72)], 1, 3),
                said(&[shops(70), shops(71)], 2, 2),
            ],
            [
                "",
                " The transaction this command sent was applied.",
                " Of the 2 transactions this command sent, 1 was applied.",
                " Of the 3 transactions this command sent, 2 were applied. A transaction shop sent of its own accord while this command ran was applied. The outcome of a transaction sent while this command ran is not known: look before sending it again.",
                " 2 transactions shop sent of its own accord while this command ran were applied. The outcomes of 2 transactions sent while this command ran are not known: look before sending them again.",
            ]
        );
    }

    /// WHO ASKS AGAIN, AS A COMMAND THAT ENDED AT THE HOLD IS TOLD. A run
    /// of one command names no wait, whatever is left of one: the run
    /// does not ask again, and a new run asks at once. A session (a
    /// command of its began) names what is left of the wait IN WHOLE
    /// SECONDS, ROUNDED UP: a millisecond left is "1 second", 1001 are "2
    /// seconds"; and where nothing is left, the next command asks.
    /// THE FAULTS: what is left rounded down; "1 seconds"; and a session
    /// told as a run of one command is.
    #[test]
    fn a_run_of_one_command_names_no_wait_and_a_session_names_what_is_left_in_whole_seconds() {
        let mut m = Live::of("who-asks-again", "alice", false);
        let one_run = [0, 1500].map(|left| m.driver.who_asks_again(left));
        m.driver.new_command();
        let session = [0, 1, 1000, 1001, 60_000].map(|left| m.driver.who_asks_again(left));
        let a_new_run = " This run does not ask again; a new run asks again at once.";
        assert_eq!(
            (one_run, session),
            (
                [a_new_run.to_string(), a_new_run.to_string()],
                [
                    " The next command asks again.".to_string(),
                    " A command sent in 1 second or later asks again.".to_string(),
                    " A command sent in 1 second or later asks again.".to_string(),
                    " A command sent in 2 seconds or later asks again.".to_string(),
                    " A command sent in 60 seconds or later asks again.".to_string(),
                ]
            )
        );
    }

    /// A FAILED RUN'S EXIT STATUS, BY WHAT IS KNOWN: 1 where none was
    /// applied and no outcome is unknown; 3 where one was applied; 4 where
    /// none is known to be applied and an outcome is not known; and 3
    /// where one was applied and another's outcome is not known.
    /// THE FAULTS: two figures exchanged; the unknown outcome put before
    /// the applied one.
    #[test]
    fn a_failed_runs_status_is_1_and_3_where_one_was_applied_and_4_where_an_outcome_is_not_known() {
        let status = |applied: &[(u32, Whose)], not_known| {
            let known = Known {
                applied: applied.to_vec(),
                not_known,
                sent: 0,
            };
            known.failed_status()
        };
        let applied = [(70, Whose::OwnAccord("shop".to_string()))];
        assert_eq!(
            (
                status(&[], 0),
                status(&applied, 0),
                status(&[], 1),
                status(&applied, 1)
            ),
            (1, 3, 4, 3)
        );
    }

    // ------------------------------------------------ the person is told
    //
    // EVERY TRANSACTION SENT IN THE BACKGROUND IS TOLD TO THE PERSON, ONCE,
    // when the network's answer is known. (These tests hand the answer in
    // where the push's end hands it: `transaction_ended`. No push runs.)

    /// What the driver's terminals WITH NO SCREEN are told on their error
    /// stream, from here on.
    pub(crate) fn error_stream(
        driver: &mut Driver,
    ) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let to = lines.clone();
        driver.to_error_stream = Box::new(move |line| to.lock().unwrap().push(line.to_string()));
        lines
    }

    /// The network's answer to THE ONE transaction sent in the background
    /// that is on its way comes. Its number in the broker.
    #[track_caller]
    fn the_answer_comes(driver: &mut Driver, result: Result<Vec<u8>>) -> u64 {
        let on_their_way: Vec<u64> = driver.acting.keys().copied().collect();
        assert_eq!(on_their_way.len(), 1, "one waits for its answer");
        driver.transaction_ended(on_their_way[0], result);
        driver.settle();
        on_their_way[0]
    }

    /// The answer of a transaction that was applied, as the host makes it for the plugin: a packed
    /// `host::Applied`, with an id, the block it is in, and no action's answer.
    fn an_applied() -> Vec<u8> {
        psio::to_pssz(&host::Applied {
            id: Some([0x5a; 32]),
            block: Some(psibase_client_plugin::stamp::Stamp {
                number: 9,
                id: "0000000900".to_string(),
            }),
            answers: None,
        })
    }

    /// What a person is told of one that exchange1 sent under [`WORDS`].
    fn told(became: &str) -> crate::background::Told {
        crate::background::Told {
            host: format!("exchange1 sent a background transaction. {became}"),
            app_says: format!("exchange1 says: {WORDS}"),
        }
    }

    #[tokio::test]
    async fn one_sent_in_the_background_is_told_once_when_its_answer_is_known_at_the_terminal_it_was_signed_for(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-told");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        // (Both terminals have a screen.)
        driver.terminal(1).can_present = true;
        driver.terminal(2).can_present = true;
        let stream = error_stream(&mut driver);
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
        // Signed and on its way: what became of it is not known, and nobody is told yet.
        assert!(driver.term(1).acted.is_empty() && driver.term(2).acted.is_empty());
        let id = the_answer_comes(&mut driver, Ok(an_applied()));
        // Terminal 1, where exchange1's view is open, is told: psicl's sentence, and the app's words apart
        // from it, as its plugin gave them.
        assert_eq!(driver.term(1).acted, [told("It was applied.")]);
        // No other terminal is; and a terminal with a screen has nothing on its error stream.
        assert!(driver.term(2).acted.is_empty());
        assert!(stream.lock().unwrap().is_empty());
        // The plugin has its answer as ever: the packed receipt, byte for byte, as an `ok`.
        let answers = ex.replies(60);
        assert_eq!(answers, [(OK.to_string(), an_applied())]);
        // ONCE: an answer handed in again tells nothing more.
        driver.transaction_ended(id, Ok(an_applied()));
        driver.settle();
        assert_eq!(driver.term(1).acted.len(), 1);
    }

    #[tokio::test]
    async fn one_that_was_sent_and_not_applied_or_has_no_answer_is_told_as_that_without_the_networks_words(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-told-not");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        driver.terminal(1).can_present = true;
        for (number, answer, became) in [
            (
                60,
                failure(kind::CHAIN, "order 7 is not open"),
                "It was not applied.",
            ),
            (
                61,
                failure(kind::OUT_OF_FUEL, "alice7 has no fuel"),
                "It was not applied.",
            ),
            (
                62,
                failure(kind::UNKNOWN_OUTCOME, "the connection ended"),
                "No answer: it may still be applied.",
            ),
        ] {
            sends_unasked(&mut driver, &ex, number, WORDS);
            assert!(was_signed(&mut driver, &ex, number));
            the_answer_comes(&mut driver, Err(anyhow!("{answer}")));
            assert_eq!(
                driver.terminal(1).acted.pop_front(),
                Some(told(became)),
                "{answer}"
            );
            assert!(driver.term(1).acted.is_empty(), "told once");
            // (The plugin has the network's own words, as ever.)
            assert_eq!(refusal(&ex, number), answer);
        }
    }

    #[tokio::test]
    async fn one_refused_before_it_was_signed_is_not_told_and_a_transaction_a_view_asked_for_never_is(
    ) {
        let (mut driver, ex, view, home) = an_exchange("bg-told-never");
        alice_can_sign(&mut driver, &home);
        driver.terminal(1).can_present = true;
        let stream = error_stream(&mut driver);
        #[track_caller]
        fn nobody_was_told(driver: &mut Driver, stream: &std::sync::Mutex<Vec<String>>) {
            // (Nor when the run ends: nothing of it is on its way.)
            driver.run_ended();
            assert!(
                driver.term(1).acted.is_empty() && driver.term(2).acted.is_empty(),
                "{:?}",
                driver.term(1).acted
            );
            assert!(stream.lock().unwrap().is_empty());
        }
        // The switch is off: refused, not signed, not told.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), not_sent(&switched_off(EX, "alice7")));
        nobody_was_told(&mut driver, &stream);
        // On, and no words: refused for that.
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        sends_unasked(&mut driver, &ex, 61, " ");
        assert_eq!(
            refusal(&ex, 61),
            not_sent("the words it is sent under: no words")
        );
        nobody_was_told(&mut driver, &stream);
        // It passed, and waits for the chain's head; the switch goes off meanwhile: refused where the key is
        // reached. It was never signed.
        let id = sends_and_waits_for_the_head(&mut driver, &ex, 62);
        switches(&driver).set(EX, false, None, 2).unwrap();
        let result = the_node_gives(&driver);
        driver.handle(Msg::SigningHead { id, result });
        driver.settle();
        assert_eq!(refusal(&ex, 62), not_sent(&switched_off(EX, "alice7")));
        nobody_was_told(&mut driver, &stream);
        // A TRANSACTION EXCHANGE1'S VIEW ASKED FOR (the person's own request), with the switch on: signed,
        // sent, applied. The person asked for it: it is not told.
        switches(&driver).set(EX, true, None, 3).unwrap();
        let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
        asks_host(&mut driver, &ex, EX, Some(serving), 63, "submit", &(pay(),));
        let id = *driver.waiting.keys().next().expect("it waits for the head");
        let result = the_node_gives(&driver);
        driver.handle(Msg::SigningHead { id, result });
        driver.settle();
        assert!(
            driver.waiting.is_empty() && ex.replies(63).is_empty(),
            "signed"
        );
        driver.transaction_ended(id, Ok(an_applied()));
        driver.settle();
        assert_eq!(
            ex.replies(63),
            [(OK.to_string(), an_applied())],
            "the plugin has its answer"
        );
        nobody_was_told(&mut driver, &stream);
    }

    #[tokio::test]
    async fn a_terminal_with_no_screen_has_the_line_on_its_error_stream_and_when_the_terminal_left_the_others_are_told(
    ) {
        let (mut driver, ex, _view, home) = an_exchange("bg-told-where");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        let stream = error_stream(&mut driver);
        let line = "exchange1 sent a background transaction. It was applied. exchange1 says: cancel order 7 at its time";
        // Terminal 1, where exchange1's view is open, has NO SCREEN: one line on its error stream, psicl's
        // part first; and not before the answer.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
        assert!(stream.lock().unwrap().is_empty());
        the_answer_comes(&mut driver, Ok(an_applied()));
        assert_eq!(*stream.lock().unwrap(), [line]);
        assert!(driver.term(1).acted.is_empty() && driver.term(2).acted.is_empty());
        // THE TERMINAL IT WAS SIGNED FOR LEFT before the answer: every terminal that is attached now is told,
        // each in its own way (2 has a screen, 3 has none).
        stream.lock().unwrap().clear();
        driver.terminal(2).can_present = true;
        driver.attach(3, None, None, crate::keep::Kept::Nothing, 0);
        sends_unasked(&mut driver, &ex, 61, WORDS);
        assert!(was_signed(&mut driver, &ex, 61));
        driver.detach(1);
        the_answer_comes(&mut driver, Ok(an_applied()));
        assert_eq!(driver.term(2).acted, [told("It was applied.")]);
        assert_eq!(*stream.lock().unwrap(), [line]);
    }

    #[tokio::test]
    async fn when_a_commands_run_ends_before_the_answer_the_person_is_told_that_once() {
        // `psicl exchange1 <command>`, with a broker of its own: one terminal, 0, with no screen, and the
        // command stands in for exchange1's view.
        let (mut driver, ex, home) = a_driver_of("bg-told-run", false, "alice7", EX);
        driver.broker.set_fuel_app("");
        alice_can_sign(&mut driver, &home);
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        driver.terminal(0).unattended = Some(Unattended { approve: false });
        driver.stand_in(EX);
        let stream = error_stream(&mut driver);
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
        let first = *driver.acting.keys().next().expect("on its way");
        sends_unasked(&mut driver, &ex, 61, "cancel order 8 at its time");
        assert!(was_signed(&mut driver, &ex, 61));
        // The first is answered while the command runs.
        driver.transaction_ended(first, Ok(an_applied()));
        driver.settle();
        assert_eq!(
            *stream.lock().unwrap(),
            ["exchange1 sent a background transaction. It was applied. exchange1 says: cancel order 7 at its time"]
        );
        // THE RUN ENDS: the other has no answer here, and the person is told that of it.
        driver.run_ended();
        assert_eq!(
            stream.lock().unwrap()[1..],
            ["exchange1 sent a background transaction. This run ended before the answer: it may still be applied. exchange1 says: cancel order 8 at its time"]
        );
        // Once.
        driver.run_ended();
        assert_eq!(stream.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_request_that_has_closed_since_is_refused_as_before_though_all_else_were_as_for_the_background(
    ) {
        let (mut driver, _ex, _view, _home) = an_exchange("bg-closed");
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        let closed = HostCall {
            root: 9_999,
            ..sent_under(EX)
        };
        assert_eq!(tried(&mut driver, closed, &[EX]), NO_LONGER_OPEN);
    }

    // ---- `background`: a plugin can know whether the person's switch is on for its app

    #[tokio::test]
    async fn background_is_true_only_when_the_switch_is_on_for_who_is_signed_in_for_the_asking_plugins_own_app(
    ) {
        let (mut driver, ex, _view, _home) = an_exchange("bg-is");
        let (chat, tokens) = (Fake::default(), Fake::default());
        assert!(driver.broker.add_plugin("chat2", Box::new(chat.clone())));
        assert!(driver.broker.add_plugin("tokens", Box::new(tokens.clone())));
        driver.settle();
        switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
        switches(&driver)
            .set("chat2", false, Some(REASON), 1)
            .unwrap();
        asks_host(&mut driver, &ex, EX, None, 70, "background", &());
        assert!(answer_of::<bool>(&ex, 70));
        // (Whose it is asked for is the broker's stamp of the asking plugin's app, and nothing in the arguments.)
        asks_host(
            &mut driver,
            &chat,
            "chat2",
            None,
            71,
            "background",
            &(EX.to_string(),),
        );
        assert!(!answer_of::<bool>(&chat, 71));
        asks_host(&mut driver, &tokens, "tokens", None, 72, "background", &());
        assert!(!answer_of::<bool>(&tokens, 72));
        // Nothing was written: the app that never asked has no row.
        assert_eq!(kept(&driver).len(), 2);
        // Another account on this home: alice7's switch is not bob8's.
        let (mut bob, bex, _bobs) = an_exchange_of("bg-is-bob", "bob8");
        crate::background::Switches::of(&bob.home, "c0ffee", "alice7")
            .set(EX, true, Some(REASON), 1)
            .unwrap();
        asks_host(&mut bob, &bex, EX, None, 70, "background", &());
        assert!(!answer_of::<bool>(&bex, 70));
        // Nobody is signed in: nothing is sent in the background, so it is not on.
        let (mut nobody, nex, _nobodys) = an_exchange_of("bg-is-nobody", "");
        switches(&nobody).set(EX, true, Some(REASON), 1).unwrap();
        asks_host(&mut nobody, &nex, EX, None, 70, "background", &());
        assert!(!answer_of::<bool>(&nex, 70));
    }

    // ---- `background_ask`: the app asks the person, once

    /// Exchange1's plugin, serving `serving` (None: of its own accord),
    /// asks the person whether it may send in the background, as its
    /// request `number`.
    fn asks_to_send(
        driver: &mut Driver,
        plugin: &Fake,
        serving: Option<u64>,
        number: u64,
        reason: &str,
    ) {
        asks_host(
            driver,
            plugin,
            EX,
            serving,
            number,
            "background_ask",
            &(reason.to_string(),),
        );
    }

    /// Exchange1's view at `seat` asks its plugin (the view's number
    /// `local`), and the plugin, serving that, asks the person, as its
    /// request `number`. The plugin's number of the view's request.
    fn the_app_asks(
        driver: &mut Driver,
        plugin: &Fake,
        view: &Fake,
        seat: SeatId,
        local: u64,
        number: u64,
    ) -> u64 {
        let serving = a_view_asks(driver, plugin, view, seat, EX, local);
        asks_to_send(driver, plugin, Some(serving), number, REASON);
        serving
    }

    /// The plugin answers the request `serving` of its view: that request is over.
    fn the_plugin_answers(driver: &mut Driver, plugin: &Fake, serving: u64) {
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            in_reply_to: Some(serving),
            method: OK.to_string(),
            ..Envelope::default()
        });
        driver.broker.notify(EX, "poke", vec![]);
        driver.settle();
    }

    const NOT_ITS_VIEW: &str = "host: background_ask: exchange1 asks this from its own open view, inside a request that view made: nobody is asked otherwise";

    /// A `background_ask` of exchange1's plugin as a host call: `root` at its root, asked for `asker`.
    fn an_ask(root: u64, asker: Asker) -> HostCall {
        HostCall {
            root,
            asker,
            method: "background_ask".to_string(),
            body: psio::to_pssz(&(REASON.to_string(),)),
            ..a_submit_of(EX, 0)
        }
    }

    #[tokio::test]
    async fn background_ask_is_refused_outside_a_request_the_apps_own_view_made_and_nobody_is_asked(
    ) {
        let (mut driver, ex, view, _home) = an_exchange("ask-outside");
        // Of its own accord (an event, a timer, a wake): no view's request is at its root.
        asks_to_send(&mut driver, &ex, None, 80, REASON);
        assert_eq!(refusal(&ex, 80), NOT_ITS_VIEW);
        // Another app's view began it, and exchange1's plugin serves that app's plugin.
        let (mall, mall_view) = (Fake::default(), Fake::default());
        assert!(driver.broker.add_plugin("mall", Box::new(mall.clone())));
        driver.open_view(1, "mall", Box::new(mall_view.clone()));
        driver.settle();
        mall_view.will_send("mall", 9, "checkout", b"");
        driver.tell_view(1, "mall", "poke", vec![]);
        driver.settle();
        let at_mall = mall.got().last().unwrap().request;
        mall.will_say(Envelope {
            instance: mall.instance(),
            request: 11,
            to: EX.to_string(),
            method: "pay".to_string(),
            on_behalf_of: Some(at_mall),
            ..Envelope::default()
        });
        driver.broker.notify("mall", "poke", vec![]);
        driver.settle();
        let for_mall = ex.got().last().unwrap().request;
        asks_to_send(&mut driver, &ex, Some(for_mall), 81, REASON);
        assert_eq!(refusal(&ex, 81), NOT_ITS_VIEW);
        // On the fields, as today's broker does not hand them out: the app's own view's open request at the
        // root, but the plugin serves another module now; and a request of its view that has closed since.
        a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
        let open: Vec<u64> = (1..10_000)
            .filter(|root| driver.views.as_ref().unwrap().asked_by(*root) == Some((1, EX)))
            .collect();
        assert_eq!(
            open.len(),
            1,
            "exchange1's view at terminal 1 has one open request"
        );
        let malls: Vec<u64> = (1..10_000)
            .filter(|root| driver.views.as_ref().unwrap().asked_by(*root) == Some((1, "mall")))
            .collect();
        assert_eq!(
            malls.len(),
            1,
            "mall's view at terminal 1 has one open request"
        );
        let said = |driver: &mut Driver, call: HostCall| {
            driver
                .plugin_call(call, None)
                .map_err(|error| format!("{error:#}"))
        };
        assert_eq!(
            said(&mut driver, an_ask(open[0], Asker::Another)),
            Err(NOT_ITS_VIEW.to_string())
        );
        assert_eq!(
            said(&mut driver, an_ask(open[0] + 1_000, Asker::OwnView)),
            Err(NOT_ITS_VIEW.to_string())
        );
        // Said to start at another app; asked by another module than the plugin; and another app's view's
        // open request at the root, whatever the call says of itself.
        assert_eq!(
            said(
                &mut driver,
                HostCall {
                    origin: "mall".to_string(),
                    ..an_ask(open[0], Asker::OwnView)
                }
            ),
            Err(NOT_ITS_VIEW.to_string())
        );
        assert_eq!(
            said(
                &mut driver,
                HostCall {
                    from: "exchange1/view".to_string(),
                    ..an_ask(open[0], Asker::OwnView)
                }
            ),
            Err(NOT_ITS_VIEW.to_string())
        );
        assert_eq!(
            said(&mut driver, an_ask(malls[0], Asker::OwnView)),
            Err(NOT_ITS_VIEW.to_string())
        );
        // The same call for the view's open request, which the plugin serves for its own view: asked.
        assert_eq!(said(&mut driver, an_ask(open[0], Asker::OwnView)), Ok(()));
        assert!(driver.question(1).is_some());
    }

    #[tokio::test]
    async fn background_ask_is_answered_from_the_row_that_is_kept_with_no_question() {
        for on in [true, false] {
            let (mut driver, ex, view, _home) = an_exchange(&format!("ask-kept-{on}"));
            switches(&driver).set(EX, on, Some(REASON), 1).unwrap();
            let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
            asks_to_send(&mut driver, &ex, Some(serving), 80, "another reason");
            assert!(driver.question(1).is_none());
            assert_eq!(answer_of::<bool>(&ex, 80), on);
            // (And the row is as it was: the reason first given, the switch.)
            assert_eq!(kept(&driver), [(EX.to_string(), on, REASON.to_string())]);
        }
    }

    #[tokio::test]
    async fn never_asked_the_person_is_asked_at_the_terminal_whose_view_asked_and_allow_is_kept_as_on(
    ) {
        let (mut driver, ex, view, home) = an_exchange("ask-allow");
        alice_can_sign(&mut driver, &home);
        // (Exchange1's view is open at terminal 2 as well: the question is the asking terminal's.)
        let other = Fake::default();
        driver.open_view(2, EX, Box::new(other.clone()));
        driver.settle();
        let serving = a_view_asks(&mut driver, &ex, &other, 2, EX, 7);
        asks_to_send(&mut driver, &ex, Some(serving), 80, REASON);
        let _ = view;
        let question = driver.question(2).expect("asked at terminal 2");
        assert_eq!(question.app, EX);
        // THE QUESTION IS PSICL'S OWN: the setting's name, psicl's sentence of what the app would like,
        // the app's reason set apart as what the app says, and what switching it on means.
        assert_eq!(question.title, "Background transactions");
        assert_eq!(
            question.lines,
            [
                "exchange1 would like to submit transactions in the background",
                "for the following purposes:",
                "",
                "  exchange1 says:",
                "  │ Cancel your orders when they expire",
                "",
                "These may use your fuel.",
                "You will be notified each time it acts.",
                "You can change this at any time with `psicl background`.",
            ]
        );
        assert_eq!(question.choices(), ["Allow", "Not now"]);
        assert!(
            ex.replies(80).is_empty() && kept(&driver).is_empty(),
            "the call waits, and nothing is kept before the answer"
        );
        driver.answer(2, Answer::Choice(0));
        assert!(answer_of::<bool>(&ex, 80));
        assert_eq!(kept(&driver), [(EX.to_string(), true, REASON.to_string())]);
        // From now on a background transaction of exchange1 is sent.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
    }

    #[tokio::test]
    async fn not_now_is_kept_as_off_and_asked_again_it_is_no_with_no_question() {
        let (mut driver, ex, view, home) = an_exchange("ask-not-now");
        alice_can_sign(&mut driver, &home);
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        driver.answer(1, Answer::Choice(1));
        assert!(!answer_of::<bool>(&ex, 80));
        assert_eq!(kept(&driver), [(EX.to_string(), false, REASON.to_string())]);
        the_app_asks(&mut driver, &ex, &view, 1, 8, 81);
        assert!(driver.question(1).is_none());
        assert!(!answer_of::<bool>(&ex, 81));
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), not_sent(&switched_off(EX, "alice7")));
    }

    #[tokio::test]
    async fn closed_with_nothing_chosen_is_no_and_nothing_is_kept_and_the_next_ask_is_put_to_the_person_again(
    ) {
        let (mut driver, ex, view, _home) = an_exchange("ask-closed");
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        driver.answer(1, Answer::Dismiss);
        assert!(!answer_of::<bool>(&ex, 80));
        assert!(kept(&driver).is_empty());
        the_app_asks(&mut driver, &ex, &view, 1, 8, 81);
        assert!(driver.question(1).is_some() && ex.replies(81).is_empty());
    }

    #[tokio::test]
    async fn a_second_ask_while_the_question_is_up_joins_it_one_question_and_every_call_answered() {
        let (mut driver, ex, view, _home) = an_exchange("ask-join");
        let other = Fake::default();
        driver.open_view(2, EX, Box::new(other.clone()));
        driver.settle();
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        the_app_asks(&mut driver, &ex, &view, 1, 8, 81);
        // (Also from the app's view at another terminal: the person has one question before them.)
        the_app_asks(&mut driver, &ex, &other, 2, 7, 82);
        assert_eq!(driver.term(1).questions.len(), 1);
        assert!(driver.question(2).is_none());
        driver.answer(1, Answer::Choice(0));
        for number in [80, 81, 82] {
            assert!(answer_of::<bool>(&ex, number), "{number}");
        }
    }

    /// THE FIGURE, written here and not read from the client: a case that
    /// read the client's own would hold for any figure.
    const JOINED_MOST: u64 = 64;

    /// What a plugin's call `number` to the host was answered, each answer
    /// in words: `yes` or `no` for the person's decision, else the text
    /// the call was refused with.
    fn answers_of(plugin: &Fake, number: u64) -> Vec<String> {
        let answers = plugin.replies(number).into_iter();
        answers
            .map(|(kind, body)| match kind == OK {
                true if psio::from_pssz::<bool>(&body).unwrap_or_default() => "yes".to_string(),
                true => "no".to_string(),
                false => psio::from_pssz::<String>(&body).unwrap_or_default(),
            })
            .collect()
    }

    /// ONE CALL MORE THAN MAY WAIT ON AN APP'S QUESTION WHETHER IT MAY SEND
    /// UNASKED IS REFUSED, AND THE 64 ARE ANSWERED WHEN THE PERSON DECIDES.
    /// Exchange1's plugin, serving one request of terminal 1's view, asks
    /// 65 times while its first is up (a plugin makes as many calls as it
    /// likes while it serves one request). THE QUESTION IS UP ONCE, at
    /// terminal 1, and the first 64 calls wait. THE 65TH IS REFUSED, as
    /// the host's own, in the one sentence alone, which names the app;
    /// not as nobody's (a terminal is there). THE MOST IS OF THE TERMINAL
    /// WHOSE VIEW ASKED, AND EACH TERMINAL HAS IT: exchange1's plugin,
    /// serving terminal 2's view, asks 65 times too. Its first 64 calls
    /// join and wait, though 64 of terminal 1's wait already, and
    /// nothing is asked at terminal 2; ITS 65TH IS REFUSED in the same
    /// sentence. THE PERSON ALLOWS IT: each of terminal 1's 64 is
    /// answered yes, and so is each of terminal 2's.
    ///
    /// FAULTS CAUGHT: no most (the 65th waits too); the oldest pushed out
    /// for the newest; the most read as one more (the 65th joins, and is
    /// answered with the person's decision all the same); a most for the
    /// app, whichever terminal's view asks (terminal 2's calls are
    /// refused); the most asked only of the terminal the question is up
    /// at (terminal 2's calls join without bound); the decision
    /// answering only the calls of the terminal it was made at; the
    /// decision answering the first call only.
    #[tokio::test]
    async fn one_call_more_than_may_wait_on_an_apps_one_question_at_a_terminal_is_refused() {
        let (mut driver, ex, view, _home) = an_exchange("ask-most");
        let other = Fake::default();
        driver.open_view(2, EX, Box::new(other.clone()));
        driver.settle();
        // SIXTY-FIVE CALLS for terminal 1's view (the plugin's requests 101 to 165).
        let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
        for number in 1..=JOINED_MOST + 1 {
            asks_to_send(&mut driver, &ex, Some(serving), 100 + number, REASON);
        }
        let (most, one_more) = (100 + JOINED_MOST, 101 + JOINED_MOST);
        let wait = (101..=most).filter(|number| ex.replies(*number).is_empty());
        let why = answers_of(&ex, one_more);
        let nobodys = why.iter().any(|why| as_error(why.clone()).is_no_terminal());
        assert_eq!(
            (asked_at(&driver, 1), wait.count() as u64, why, nobodys),
            (
                vec![crate::background::NAME.to_string()],
                JOINED_MOST,
                vec![too_many_from(EX)],
                false
            )
        );
        // SIXTY-FIVE CALLS for terminal 2's view (the plugin's requests 201 to 265).
        let there = a_view_asks(&mut driver, &ex, &other, 2, EX, 7);
        for number in 1..=JOINED_MOST + 1 {
            asks_to_send(&mut driver, &ex, Some(there), 200 + number, REASON);
        }
        let (most_there, one_more_there) = (200 + JOINED_MOST, 201 + JOINED_MOST);
        let wait = (201..=most_there).filter(|number| ex.replies(*number).is_empty());
        let why = answers_of(&ex, one_more_there);
        let nobodys = why.iter().any(|why| as_error(why.clone()).is_no_terminal());
        let up = (asked_at(&driver, 1).len(), asked_at(&driver, 2).len());
        assert_eq!(
            (up, wait.count() as u64, why, nobodys),
            ((1, 0), JOINED_MOST, vec![too_many_from(EX)], false)
        );
        // THE PERSON ALLOWS IT.
        driver.answer(1, Answer::Choice(0));
        let yes = |calls: std::ops::RangeInclusive<u64>| {
            let allowed = calls.filter(|number| answers_of(&ex, *number) == ["yes"]);
            allowed.count() as u64
        };
        assert_eq!(
            (yes(101..=most), yes(201..=most_there)),
            (JOINED_MOST, JOINED_MOST)
        );
    }

    #[tokio::test]
    async fn the_request_it_was_asked_in_ended_before_the_person_answered_refused_and_nothing_kept()
    {
        let (mut driver, ex, view, _home) = an_exchange("ask-ended");
        let serving = the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        assert!(driver.question(1).is_some());
        the_plugin_answers(&mut driver, &ex, serving);
        assert_eq!(
            refusal(&ex, 80),
            "host: background_ask: the request this was asked in ended before the person answered"
        );
        assert!(driver.question(1).is_none(), "the question is taken down");
        assert!(
            driver.question_since.is_none(),
            "no question is open: no wait is paused any more"
        );
        assert!(kept(&driver).is_empty());
    }

    #[tokio::test]
    async fn of_two_calls_that_wait_the_one_whose_request_ended_is_refused_and_the_question_stays_for_the_other(
    ) {
        let (mut driver, ex, view, _home) = an_exchange("ask-two");
        let first = the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        the_app_asks(&mut driver, &ex, &view, 1, 8, 81);
        the_plugin_answers(&mut driver, &ex, first);
        assert_eq!(refusal(&ex, 80), format!("host: {ASK_ENDED}"));
        assert!(ex.replies(81).is_empty() && driver.question(1).is_some());
        driver.answer(1, Answer::Choice(0));
        assert!(answer_of::<bool>(&ex, 81));
        assert_eq!(kept(&driver), [(EX.to_string(), true, REASON.to_string())]);
    }

    #[tokio::test]
    async fn the_view_closed_or_its_terminal_left_before_the_person_answered_refused_and_nothing_kept(
    ) {
        let (mut driver, ex, view, _home) = an_exchange("ask-left");
        // The view is started again (closed, and opened): what the one before it asked is over.
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        let again = Fake::default();
        driver.open_view(1, EX, Box::new(again.clone()));
        driver.settle();
        assert_eq!(refusal(&ex, 80), format!("host: {ASK_ENDED}"));
        assert!(driver.question(1).is_none() && kept(&driver).is_empty());
        // The terminal leaves.
        the_app_asks(&mut driver, &ex, &again, 1, 7, 81);
        driver.detach(1);
        assert_eq!(refusal(&ex, 81), format!("host: {ASK_ENDED}"));
        assert!(kept(&driver).is_empty());
    }

    #[tokio::test]
    async fn the_plugin_that_asked_no_longer_waits_the_question_is_taken_down_and_nothing_kept() {
        // A psicl with a broker of its own, a person at its terminal, exchange1's view open there. (It has
        // no second record of its views' requests: a question is over when the plugin's call is.)
        let (mut driver, ex, _home) = a_driver_of("ask-restart", false, "alice7", EX);
        let view = Fake::default();
        driver.open_view(0, EX, Box::new(view.clone()));
        driver.settle();
        the_app_asks(&mut driver, &ex, &view, 0, 7, 80);
        assert!(driver.question(0).is_some());
        // The plugin is started again: what the one before it asked, nobody waits for.
        assert!(driver.broker.add_plugin(EX, Box::new(Fake::default())));
        driver.settle();
        assert!(driver.question(0).is_none(), "the question is taken down");
        assert!(kept(&driver).is_empty());
    }

    #[tokio::test]
    async fn a_run_nobody_sits_at_is_not_asked_yes_or_not_and_a_row_once_there_is_answered_from() {
        const NOBODY: &str = "host: background_ask: nobody is here to be asked: open exchange1 at a terminal to be asked";
        for approve in [false, true] {
            // A script (`psicl exchange1 <command>`, `psicl call`): a broker of its own, and the run makes
            // the request the app's view would.
            let (mut driver, ex, _home) =
                a_driver_of(&format!("ask-script-{approve}"), false, "alice7", EX);
            driver.terminal(0).unattended = Some(Unattended { approve });
            driver.stand_in(EX);
            driver.broker.request_as(
                &psibase_client_plugin::envelope::view_address(EX),
                EX,
                "cmd_run",
                vec![],
            );
            driver.settle();
            let serving = ex.got().last().unwrap().request;
            // (With no view's request at its root nobody's view asked, whatever is said of the asker: this
            // process has no record of its own to say otherwise.)
            assert_eq!(
                driver
                    .plugin_call(an_ask(0, Asker::OwnView), None)
                    .map_err(|error| format!("{error:#}")),
                Err(NOT_ITS_VIEW.to_string())
            );
            asks_to_send(&mut driver, &ex, Some(serving), 80, REASON);
            assert_eq!(refusal(&ex, 80), NOBODY, "--yes: {approve}");
            assert!(driver.question(0).is_none() && kept(&driver).is_empty());
            switches(&driver).set(EX, true, Some(REASON), 1).unwrap();
            asks_to_send(&mut driver, &ex, Some(serving), 81, REASON);
            assert!(answer_of::<bool>(&ex, 81));
        }
        // A terminal of a broker process that was opened with `--yes`: the same.
        let (mut driver, ex, _home) = an_exchange_of("ask-yes-terminal", "alice7");
        let view = Fake::default();
        driver.attach(
            1,
            Some(Unattended { approve: true }),
            None,
            crate::keep::Kept::Nothing,
            0,
        );
        driver.open_view(1, EX, Box::new(view.clone()));
        driver.settle();
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        assert_eq!(refusal(&ex, 80), NOBODY);
    }

    #[tokio::test]
    async fn the_reason_is_plain_words_of_at_most_the_stated_length_otherwise_nobody_is_asked() {
        let (mut driver, ex, view, _home) = an_exchange("ask-reason");
        let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
        let long = "r".repeat(161);
        for (number, reason, fault) in [
            (80, "", "no words"),
            (81, long.as_str(), "more than 160 characters"),
            (
                82,
                "<b>Allow</b>\u{202e}etirw",
                "not plain text (one line, no control characters)",
            ),
        ] {
            asks_to_send(&mut driver, &ex, Some(serving), number, reason);
            assert_eq!(
                refusal(&ex, number),
                format!("host: background_ask: the reason: {fault}")
            );
        }
        // At the limit it is asked, and ALL of it is shown, as it was written: in rows that fit the
        // question's box, each set apart as the app's.
        asks_to_send(&mut driver, &ex, Some(serving), 83, &"r".repeat(160));
        let question = driver.question(1).expect("asked");
        let shown: Vec<&str> = question
            .lines
            .iter()
            .filter_map(|line| line.strip_prefix("  │ "))
            .collect();
        assert_eq!(shown.concat(), "r".repeat(160));
        assert!(
            question
                .lines
                .iter()
                .all(|line| line.chars().count() <= crate::background::QUESTION_WIDTH),
            "{:?}",
            question.lines
        );
    }

    #[tokio::test]
    async fn background_ask_with_nobody_signed_in_is_said_as_that_and_nobody_is_asked() {
        let (mut driver, ex, _home) = an_exchange_of("ask-nobody", "");
        let view = Fake::default();
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, EX, Box::new(view.clone()));
        driver.settle();
        the_app_asks(&mut driver, &ex, &view, 1, 7, 80);
        assert_eq!(refusal(&ex, 80), "not-signed-in: sign in first");
    }

    // ---- `wake_at`: one wake, at a time

    /// `app`'s plugin asks to be woken at `unix_seconds`, as its request `number`.
    fn wakes_at(driver: &mut Driver, plugin: &Fake, app: &str, number: u64, unix_seconds: u64) {
        asks_host(
            driver,
            plugin,
            app,
            None,
            number,
            "wake_at",
            &(unix_seconds,),
        );
    }

    /// The timer of `app`'s pending wake comes.
    fn the_timer_comes(driver: &mut Driver, app: &str, turn: u64) {
        driver.handle(Msg::PluginWake {
            app: app.to_string(),
            turn,
        });
        driver.settle();
    }

    /// The plugin was woken: its call was answered, with nothing.
    fn woken(plugin: &Fake, number: u64) -> bool {
        plugin.replies(number) == [(OK.to_string(), Vec::new())]
    }

    #[tokio::test]
    async fn a_wake_is_answered_at_the_time_and_never_before_it_whenever_its_timer_comes() {
        let (mut driver, ex, _view, _home) = an_exchange("wake-at");
        let at = driver.now() / 1000 + 100;
        wakes_at(&mut driver, &ex, EX, 90, at);
        let turn = driver.plugin_wakes[EX].turn;
        // The timer comes early (by the clock about a minute is left): nothing is answered, and what is
        // left is waited for.
        driver.ahead_ms += 40_000;
        the_timer_comes(&mut driver, EX, turn);
        assert!(ex.replies(90).is_empty());
        let again = driver
            .plugin_wakes
            .get(EX)
            .expect("it is still pending")
            .turn;
        // At the time: answered. ONE wake: nothing is set again.
        driver.ahead_ms += 61_000;
        the_timer_comes(&mut driver, EX, again);
        assert!(woken(&ex, 90));
        assert!(driver.plugin_wakes.is_empty());
    }

    #[tokio::test]
    async fn a_time_that_has_passed_or_is_now_is_answered_at_once() {
        let (mut driver, ex, _view, _home) = an_exchange("wake-past");
        let now = driver.now() / 1000;
        for (number, at) in [(90, now - 5), (91, now), (92, 0)] {
            wakes_at(&mut driver, &ex, EX, number, at);
            assert!(woken(&ex, number), "{at}");
        }
        assert!(driver.plugin_wakes.is_empty());
    }

    #[tokio::test]
    async fn one_wake_is_pending_for_an_app_a_later_one_replaces_it_and_another_apps_is_its_own() {
        let (mut driver, ex, _view, _home) = an_exchange("wake-one");
        let chat = Fake::default();
        assert!(driver.broker.add_plugin("chat2", Box::new(chat.clone())));
        driver.open_view(2, "chat2", Box::new(Fake::default()));
        driver.settle();
        let at = driver.now() / 1000 + 100;
        wakes_at(&mut driver, &ex, EX, 90, at);
        let first = driver.plugin_wakes[EX].turn;
        wakes_at(&mut driver, &chat, "chat2", 91, at);
        wakes_at(&mut driver, &ex, EX, 92, at + 50);
        assert_eq!(refusal(&ex, 90), "host: wake_at: replaced by a later wake");
        assert!(chat.replies(91).is_empty() && ex.replies(92).is_empty());
        // The first one's timer, should it come all the same, answers nothing: not even past the later
        // one's time. That one is answered when its own timer comes.
        let second = driver.plugin_wakes[EX].turn;
        driver.ahead_ms += 151_000;
        the_timer_comes(&mut driver, EX, first);
        assert!(ex.replies(92).is_empty());
        let chats = driver.plugin_wakes["chat2"].turn;
        the_timer_comes(&mut driver, "chat2", chats);
        assert!(woken(&chat, 91));
        the_timer_comes(&mut driver, EX, second);
        assert!(woken(&ex, 92));
    }

    #[tokio::test]
    async fn a_wake_is_kept_while_a_view_of_the_app_is_open_refused_with_none_and_ends_with_the_last(
    ) {
        let (mut driver, ex, _home) = an_exchange_of("wake-view", "alice7");
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.attach(3, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, "chat2", Box::new(Fake::default()));
        driver.settle();
        let at = driver.now() / 1000 + 100;
        wakes_at(&mut driver, &ex, EX, 90, at);
        assert_eq!(
            refusal(&ex, 90),
            "host: wake_at: a wake is kept while a view of exchange1 is open: none is"
        );
        driver.open_view(2, EX, Box::new(Fake::default()));
        driver.open_view(3, EX, Box::new(Fake::default()));
        driver.settle();
        wakes_at(&mut driver, &ex, EX, 91, at);
        // It ends when the last one closes, not when another does.
        driver.detach(2);
        assert!(ex.replies(91).is_empty() && driver.plugin_wakes.contains_key(EX));
        driver.detach(3);
        assert_eq!(
            refusal(&ex, 91),
            "host: wake_at: the last view of exchange1 closed"
        );
    }

    #[tokio::test]
    async fn a_wakes_time_is_no_later_than_the_stated_one_and_what_is_refused_replaces_nothing() {
        let (mut driver, ex, _view, _home) = an_exchange("wake-latest");
        let at = driver.now() / 1000 + 100;
        wakes_at(&mut driver, &ex, EX, 90, at);
        wakes_at(&mut driver, &ex, EX, 91, 10_000_000_000);
        assert_eq!(
            refusal(&ex, 91),
            "host: wake_at: the time is whole seconds since 1970"
        );
        assert!(
            ex.replies(90).is_empty(),
            "what was refused replaced nothing"
        );
        // The latest there is is a time.
        wakes_at(&mut driver, &ex, EX, 92, 9_999_999_999);
        assert_eq!(refusal(&ex, 90), "host: wake_at: replaced by a later wake");
        assert!(ex.replies(92).is_empty());
    }

    #[tokio::test]
    async fn a_wake_comes_by_the_runs_own_clock_with_nobody_asking_for_it() {
        let (mut driver, ex, _view, _home) = an_exchange("wake-clock");
        // (Two whole seconds on: between one and two seconds from now.)
        let at = driver.now() / 1000 + 2;
        wakes_at(&mut driver, &ex, EX, 90, at);
        assert!(ex.replies(90).is_empty());
        let end = Instant::now() + Duration::from_secs(30);
        while ex.replies(90).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(500)).await;
        }
        assert!(woken(&ex, 90));
    }

    /// The plugin, serving `serving`, has its app's view presented for
    /// the decision `request` and answers that the user decides first.
    fn the_plugin_needs_a_decision(
        driver: &mut Driver,
        plugin: &Fake,
        serving: u64,
        request: &str,
        number: u64,
    ) {
        a_plugin_needs_a_decision(driver, plugin, "shop", serving, request, number);
    }

    /// The same of `app`'s plugin: `present` is its call `number` to the
    /// host, and its answer to what it serves is the refusal
    /// [`decide_in`].
    fn a_plugin_needs_a_decision(
        driver: &mut Driver,
        plugin: &Fake,
        app: &str,
        serving: u64,
        request: &str,
        number: u64,
    ) {
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: HOST.to_string(),
            method: "present".to_string(),
            body: psio::to_pssz(&("request".to_string(), request.to_string())),
            on_behalf_of: Some(serving),
            ..Envelope::default()
        });
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            in_reply_to: Some(serving),
            method: ERROR.to_string(),
            body: psio::to_pssz(&decide_in(app, request)),
            ..Envelope::default()
        });
        driver.broker.notify(app, "poke", vec![]);
        driver.settle();
    }

    /// What such a plugin refuses an asking with: the person decides
    /// `request` first, in `app`'s view.
    fn decide_in(app: &str, request: &str) -> String {
        format!("needs-user: {app} {request}: decide in {app}")
    }

    /// The failures a view was answered to its request 7.
    #[test]
    fn a_subscription_goes_to_the_door_of_its_content_type() {
        let sent = |request: host::Query, to_break: Option<&mut u32>| match subscription(
            7, "forum", request, to_break,
        ) {
            Ok(events::Command::Subscribe {
                sub,
                service,
                target,
                query,
                content_type,
            }) => Ok((sub, service, target, query, content_type)),
            Ok(_) => panic!("a subscription"),
            Err(error) => Err(error.to_string()),
        };
        // GraphQL text: as it always was (the node's default content type).
        assert_eq!(
            sent(host::Query::graphql("{ mine }"), None),
            Ok((
                7,
                "forum".to_string(),
                "/graphql".to_string(),
                b"{ mine }".to_vec(),
                None
            ))
        );
        // A pql request: its bytes, which are no text, to `/pql`, and the
        // node is to say of them what they are, `application/x-pql`, byte
        // for byte: a door that takes pql requests may refuse a body that
        // says it is plain bytes. THE FAULT: the type the plugin library's
        // door names for `/pql` handed on as it is.
        let body = vec![0xff, 0, 0xc3, 0x28];
        assert_eq!(
            sent(host::Query::pql(body.clone()), None),
            Ok((
                7,
                "forum".to_string(),
                "/pql".to_string(),
                body.clone(),
                Some("application/x-pql".to_string())
            ))
        );
        // The schema is fetched (`query`), never subscribed to; and what
        // goes to `/graphql` is text.
        assert!(sent(host::Query::pql_schema(), None)
            .unwrap_err()
            .contains("is read, not subscribed to"));
        assert!(sent(
            host::Query {
                content_type: host::GRAPHQL.into(),
                body: body.clone()
            },
            None
        )
        .is_err());
        // The development switch breaks a pql subscription as it breaks a text one.
        let mut left = 1;
        assert_eq!(
            sent(host::Query::pql(body.clone()), Some(&mut left))
                .unwrap()
                .2,
            "/graphql"
        );
        assert_eq!(
            (
                left,
                sent(host::Query::pql(body), Some(&mut left)).unwrap().2
            ),
            (0, "/pql".to_string())
        );
    }

    fn failures(view: &Fake) -> Vec<String> {
        failures_of(view, 7)
    }

    /// The failures a view was answered to its request `number`.
    fn failures_of(view: &Fake, number: u64) -> Vec<String> {
        view.replies(number)
            .into_iter()
            .filter(|(method, _)| method == ERROR)
            .map(|(_, body)| psio::from_pssz::<String>(&body).unwrap())
            .collect()
    }

    #[test]
    fn what_was_offered_ends_on_real_time_while_another_terminal_sits_at_an_open_question() {
        use psibase_broker::broker::{PRESENTATION_TIMEOUT_MS, REQUEST_TIMEOUT_MS};
        let (mut driver, plugin, one, two, _home) = two_terminals("expiry");
        // Terminal 1 is offered a decision in shop's view: its request
        // waits for it, for as long as what is offered lives.
        driver.terminal(1).can_present = true;
        let offered = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_needs_a_decision(&mut driver, &plugin, offered, "r1", 81);
        assert_eq!(
            driver.term(1).presentations.len(),
            1,
            "it is shown on terminal 1"
        );
        assert!(failures(&one).is_empty());
        // Terminal 2: its view's request waits for the plugin (a WAIT),
        // and the plugin asks its person a question, which stays open.
        let waits = the_view_asks(&mut driver, &plugin, &two, 2);
        the_plugin_asks(&mut driver, &plugin, Some(waits), 82);
        assert!(driver.question(2).is_some() && driver.question(1).is_none());
        // 29 minutes with that question open: nothing is over.
        driver.ahead_ms += PRESENTATION_TIMEOUT_MS - 60_000;
        driver.tick();
        driver.settle();
        assert!(failures(&one).is_empty() && failures(&two).is_empty());
        // 31 minutes: what terminal 1 was offered is over, on real time,
        // though terminal 2 still sits at its question...
        driver.ahead_ms += 2 * 60_000;
        driver.tick();
        driver.settle();
        assert_eq!(
            failures(&one),
            ["timed out"],
            "the offer's life is not lengthened by another terminal's question"
        );
        // ...and what only WAITS (terminal 2's request to the plugin) was
        // not timed while its person was asked.
        assert!(driver.question(2).is_some() && failures(&two).is_empty());
        // Answered: the wait is timed again, with what it had left.
        driver.answer(2, Answer::Choice(0));
        driver.ahead_ms += REQUEST_TIMEOUT_MS - 10_000;
        driver.tick();
        driver.settle();
        assert!(failures(&two).is_empty(), "a module's own time to answer");
        driver.ahead_ms += 20_000;
        driver.tick();
        driver.settle();
        assert_eq!(failures(&two), ["timed out"]);
    }

    #[test]
    fn a_wait_is_paused_while_its_own_terminals_question_stays_open_however_long() {
        use psibase_broker::broker::REQUEST_TIMEOUT_MS;
        let (mut driver, plugin, one, _two, _home) = two_terminals("wait");
        let waits = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(waits), 91);
        // Told the time again and again while the question is open.
        for _ in 0..10 {
            driver.ahead_ms += REQUEST_TIMEOUT_MS;
            driver.tick();
            driver.settle();
        }
        assert!(failures(&one).is_empty() && driver.question(1).is_some());
    }

    /// WITH A QUESTION OPEN, A STEP WAITS FOR THE NEXT DEADLINE THAT CAN
    /// COME, whatever limit its caller gave. What a terminal was offered
    /// ends on real time, and the step ends then. A WAIT has no end while
    /// the question is open: no step ends for it.
    ///
    /// FAULTS CAUGHT: no deadline counted while a question is open (as it
    /// was: the caller's limit, a second at most, stood in for it); a
    /// wait's deadline counted with a question open (a wake for nothing,
    /// again and again); what is held not counted.
    #[tokio::test]
    async fn with_a_question_open_a_step_ends_when_what_was_offered_ends_and_not_for_a_wait() {
        use psibase_broker::broker::{PRESENTATION_TIMEOUT_MS, REQUEST_TIMEOUT_MS};
        // A WAIT ALONE, and its terminal's question open. Were the wait timed, its time would be over
        // in 200 ms. The step lasts as long as its caller said, and nothing is over.
        let (mut driver, plugin, one, _two, _home) = two_terminals("f2-wait");
        let waits = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(waits), 91);
        assert!(driver.question(1).is_some());
        driver.ahead_ms += REQUEST_TIMEOUT_MS - 200;
        let (began, limit) = (Instant::now(), Duration::from_millis(700));
        assert!(!driver.step(limit).await);
        assert!(
            began.elapsed() >= limit,
            "the step ended for a wait that has no end, after {:?}",
            began.elapsed()
        );
        assert!(failures(&one).is_empty() && driver.question(1).is_some());

        // WHAT TERMINAL 1 WAS OFFERED ENDS IN 300 ms, while terminal 2 sits at a question (and its
        // view's request waits). The step's caller gave it 6 s: it ends when the offer does, and
        // the offer is over then. Terminal 2's wait is not.
        let (mut driver, plugin, one, two, _home) = two_terminals("f2-offer");
        driver.terminal(1).can_present = true;
        let offered = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_needs_a_decision(&mut driver, &plugin, offered, "r1", 81);
        assert_eq!(driver.term(1).presentations.len(), 1);
        let waits = the_view_asks(&mut driver, &plugin, &two, 2);
        the_plugin_asks(&mut driver, &plugin, Some(waits), 82);
        assert!(driver.question(2).is_some() && failures(&one).is_empty());
        driver.ahead_ms += PRESENTATION_TIMEOUT_MS - 300;
        let began = Instant::now();
        assert!(!driver.step(Duration::from_secs(6)).await);
        assert!(
            began.elapsed() < Duration::from_secs(4),
            "the step did not end when the offer did: it took {:?}",
            began.elapsed()
        );
        assert_eq!(failures(&one), ["timed out"]);
        assert!(driver.question(2).is_some() && failures(&two).is_empty());
    }

    #[test]
    fn a_terminal_that_leaves_takes_its_questions_with_it_and_they_never_become_anothers() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("left");
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 51);
        assert!(driver.question(1).is_some());
        driver.detach(1);
        assert!(
            as_error(refusal(&plugin, 51)).is_no_terminal(),
            "its open question is refused: nobody answered it, and nobody said no"
        );
        assert!(driver.question(2).is_none());
        assert_eq!(driver.seats(), [2]);
        // What the plugin still asks for that request is nobody's now.
        the_plugin_asks(&mut driver, &plugin, Some(serving), 52);
        assert!(
            driver.question(2).is_none(),
            "never the terminal that is still there"
        );
        assert!(refusal(&plugin, 52).contains("nobody is here"));
    }

    #[test]
    fn yes_given_beforehand_is_one_terminals_and_not_the_others() {
        let (mut driver, plugin, one, two, _home) = two_terminals("yes");
        driver.terminal(2).unattended = Some(Unattended { approve: true });
        let serving = the_view_asks(&mut driver, &plugin, &two, 2);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 61);
        assert_eq!(
            plugin.replies(61),
            [(OK.to_string(), psio::to_pssz(&0u32))],
            "terminal 2 said yes beforehand"
        );
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 62);
        assert!(
            plugin.replies(62).is_empty() && driver.question(1).is_some(),
            "terminal 1 did not: its person is asked"
        );
    }

    #[test]
    fn a_views_screen_calls_are_its_own_terminals() {
        let (mut driver, _plugin, _one, two, _home) = two_terminals("screen");
        two.will_send(
            HOST,
            0,
            "hint",
            &psio::to_pssz(&("two's hint".to_string(),)),
        );
        two.will_send(HOST, 0, "quit", b"");
        driver.tell_view(2, "shop", "poke", vec![]);
        driver.settle();
        assert_eq!(
            driver.term(2).hints.get("shop").map(String::as_str),
            Some("two's hint")
        );
        assert_eq!(driver.term(2).view_done.as_deref(), Some("shop"));
        assert!(driver.term(1).hints.is_empty() && driver.term(1).view_done.is_none());
        // Signing out ends the session of the terminal it was asked on.
        two.will_send(HOST, 0, "sign_out", b"");
        driver.tell_view(2, "shop", "poke", vec![]);
        driver.settle();
        assert!(driver.term(2).quit && driver.term(2).switch == Some(None));
        assert!(!driver.term(1).quit && driver.term(1).switch.is_none());
    }

    #[test]
    fn a_plugins_event_is_every_terminals_to_hear_once() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("heard");
        plugin.will_send(VIEWS, 0, "notice", &psio::to_pssz(&("paid".to_string(),)));
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        assert_eq!((driver.heard(1).len(), driver.heard(2).len()), (1, 1));
        assert_eq!((driver.heard(1).len(), driver.heard(2).len()), (0, 0));
    }

    /// What the terminal `seat` is kept of the plugins' events, taken as
    /// its turn takes it: each with its app and its text, in the order
    /// kept (one that is no text by its name).
    fn kept_of_events(driver: &mut Driver, seat: SeatId) -> Vec<(String, String)> {
        let kept = driver.heard(seat).into_iter();
        kept.map(|event| {
            let app = psibase_client_plugin::envelope::app_of(&event.from).to_string();
            match psio::from_pssz::<(String,)>(&event.body) {
                Ok((text,)) => (app, text),
                Err(_) => (app, format!("no text: {}", event.method)),
            }
        })
        .collect()
    }

    /// OF ALL A PLUGIN SAYS IN ONE DELIVERY A TERMINAL IS KEPT ONE ENTRY:
    /// ITS APP'S LAST NOTICE. The plugin says a hundred notices and,
    /// between them, a hundred events of another name, all with one
    /// delivery. Each terminal is kept what its notice line reads of
    /// that (`tui::App::settle` shows the last notice it is handed): one
    /// entry, the hundredth notice.
    ///
    /// FAULTS CAUGHT: every event kept (two hundred entries a terminal);
    /// every notice kept (a hundred); an app's first notice kept in
    /// place of its last.
    #[test]
    fn of_all_a_plugin_says_in_one_delivery_a_terminal_is_kept_its_apps_last_notice() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("heard-many");
        for number in 1..=100u64 {
            plugin.will_send(VIEWS, 0, "changed", &psio::to_pssz(&number));
            let text = psio::to_pssz(&(format!("n {number}"),));
            plugin.will_send(VIEWS, 0, "notice", &text);
        }
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        let mut kept = |seat| {
            let all = kept_of_events(&mut driver, seat);
            (all.len(), all.last().cloned())
        };
        let last = (1, Some(("shop".to_string(), "n 100".to_string())));
        assert_eq!((kept(1), kept(2)), (last.clone(), last));
    }

    /// OF EACH APP ITS LAST NOTICE THAT IS A TEXT, THE NEWEST LAST. shop
    /// says `a1`, the mall says `b1`, shop says `a2`, and then shop says
    /// a notice whose body is no text. A terminal is kept the mall's `b1`
    /// and after it shop's `a2`: the notice line shows the last one it is
    /// handed that is not of the app in front, so the order is the order
    /// in which they were said, and a notice it could not read takes the
    /// place of none it could.
    ///
    /// FAULTS CAUGHT: one notice kept in all, whichever app's (the
    /// mall's is gone); an app's first notice kept in place of its last;
    /// an app's new notice put where its earlier one was (shop's before
    /// the mall's); a notice that is no text kept as the app's last.
    #[test]
    fn a_terminal_is_kept_each_apps_last_notice_that_is_a_text_the_newest_last() {
        let (mut driver, plugin, _one, _two, _home) = two_terminals("heard-apps");
        let mall = a_mall(&mut driver);
        // (An app's events come out of the broker where a view of it is open.)
        driver.open_view(1, "mall", Box::new(Fake::default()));
        driver.settle();
        let mut says = |who: &Fake, app: &str, body: Vec<u8>| {
            who.will_send(VIEWS, 0, "notice", &body);
            driver.broker.notify(app, "poke", vec![]);
            driver.settle();
        };
        let text = |text: &str| psio::to_pssz(&(text.to_string(),));
        says(&plugin, "shop", text("a1"));
        says(&mall, "mall", text("b1"));
        says(&plugin, "shop", text("a2"));
        says(&plugin, "shop", vec![]);
        let of = |app: &str, text: &str| (app.to_string(), text.to_string());
        assert_eq!(
            kept_of_events(&mut driver, 1),
            [of("mall", "b1"), of("shop", "a2")]
        );
    }

    #[test]
    fn the_block_to_read_from_and_to_push_after_is_the_asking_terminals() {
        let (mut driver, _plugin, _one, _two, _home) = two_terminals("floor");
        driver.terminal(2).at_least = 50;
        assert_eq!(
            (
                driver.floor(Some(1)),
                driver.floor(Some(2)),
                driver.floor(None)
            ),
            (0, 50, 0)
        );
        // The session's own last transaction is everybody's floor.
        driver.last_applied = Some(LastApplied {
            block: psibase_client_plugin::stamp::Stamp {
                number: 40,
                id: String::new(),
            },
        });
        assert_eq!(
            (
                driver.floor(Some(1)),
                driver.floor(Some(2)),
                driver.floor(None)
            ),
            (40, 50, 40)
        );
    }

    #[test]
    fn a_question_open_on_any_terminal_is_seen_by_the_drivers_clock() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("clock");
        assert!(!driver.questions_open());
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 71);
        assert!(driver.questions_open() && driver.question_since.is_some());
        driver.answer(1, Answer::Dismiss);
        assert!(!driver.questions_open() && driver.question_since.is_none());
    }

    #[test]
    fn a_psicl_with_a_broker_of_its_own_has_one_terminal_and_what_its_views_ask_for_is_its() {
        let (mut driver, plugin, _home) = a_driver("own", false);
        assert_eq!(driver.seats(), [0]);
        // The block a read is answered at is the one terminal's whatever the root (`whose`). WHO ASKED is
        // the terminal for a member view's request (the broker's word for it), and nobody where no request
        // is served.
        let asked = |root| driver.terminal_that_asked(root);
        assert_eq!(
            ((driver.whose(0), driver.whose(17)), (asked(0), asked(17))),
            ((Some(0), Some(0)), (None, Some(0)))
        );
        // A plugin's question of its own accord is nobody's: its one terminal is not asked.
        the_plugin_asks(&mut driver, &plugin, None, 81);
        assert_eq!(
            came_of(&mut driver, &plugin, 81),
            (Vec::new(), nobody_is_here_to("be asked: Really?"))
        );
    }

    // -----------------------------------------------------------------
    // With a broker of its own: what nobody asked for is shown to nobody

    /// A psicl with a broker of its own that a person sits at (a guest's, `psicl open --private`): its one
    /// terminal, 0, has a screen; `shop`'s plugin runs, and `shop`'s view is the broker's member.
    fn at_its_own_screen(name: &str) -> (Driver, Fake, Fake, OwnHome) {
        let (mut driver, plugin, home) = a_driver(name, false);
        driver.terminal(0).can_present = true;
        let view = Fake::default();
        driver.open_view(0, "shop", Box::new(view.clone()));
        driver.settle();
        (driver, plugin, view, home)
    }

    /// Shop's plugin has its app's view presented for the decision `request` while it serves `serving` (None:
    /// of its own accord), as its request `number`.
    fn the_plugin_presents(
        driver: &mut Driver,
        plugin: &Fake,
        serving: Option<u64>,
        request: &str,
        number: u64,
    ) {
        let arguments = ("request".to_string(), request.to_string());
        asks_host(
            driver, plugin, "shop", serving, number, "present", &arguments,
        );
    }

    /// What came of the plugin's host call `number`, in words: WHAT IS BEFORE THE PERSON at terminal 0 (the
    /// views brought to the front, the questions drawn), and what the plugin was answered at once. What is
    /// before the person is taken down as it is read: the next call is judged alone.
    fn came_of(driver: &mut Driver, plugin: &Fake, number: u64) -> (Vec<String>, Vec<String>) {
        let terminal = driver.terminal(0);
        let mut before: Vec<String> = terminal
            .presentations
            .drain(..)
            .map(|shown| format!("{}'s view, for {}", shown.app, shown.request))
            .collect();
        before.extend(
            terminal
                .questions
                .drain(..)
                .map(|question| format!("the question {:?}", question.title)),
        );
        (before, answered(plugin, number))
    }

    /// What the plugin was answered to its request `number`, in words.
    pub(crate) fn answered(plugin: &Fake, number: u64) -> Vec<String> {
        plugin
            .replies(number)
            .into_iter()
            .map(|(method, body)| match method == ERROR {
                true => format!("refused: {}", psio::from_pssz::<String>(&body).unwrap()),
                false => format!("{method}: {body:?}"),
            })
            .collect()
    }

    /// The host's own refusal, as [`came_of`] words it: nobody is there (`no_terminal`).
    fn nobody_is_here_to(what: &str) -> Vec<String> {
        vec![format!(
            "refused: {}",
            no_terminal(format!("nobody is here to {what}"))
        )]
    }

    /// The same for shop's view that is not brought to the front for `request`.
    fn not_shown(request: &str) -> Vec<String> {
        let refusal =
            psibase_client_plugin::Error::needs_user("shop", request, "no view can be shown now");
        vec![format!("refused: {refusal}")]
    }

    #[test]
    fn with_a_broker_of_its_own_what_no_view_asked_for_is_put_before_nobody() {
        let (mut driver, plugin, _view, _home) = at_its_own_screen("own-nobody");
        // Shop's plugin MERELY RUNS: it serves no request of the person's (an event, a timer, a task of its
        // own). It has its view brought to the front, asks a question of its own wording, and asks for the
        // chooser of files, to open and to keep.
        let mut came = Vec::new();
        the_plugin_presents(&mut driver, &plugin, None, "r1", 41);
        came.push(("present", came_of(&mut driver, &plugin, 41)));
        the_plugin_asks(&mut driver, &plugin, None, 42);
        came.push(("ask", came_of(&mut driver, &plugin, 42)));
        let (pick, save) = ((options(true),), ("report.pdf".to_string(),));
        asks_host(&mut driver, &plugin, "shop", None, 43, "pick_files", &pick);
        came.push(("pick_files", came_of(&mut driver, &plugin, 43)));
        asks_host(&mut driver, &plugin, "shop", None, 44, "save_file", &save);
        came.push(("save_file", came_of(&mut driver, &plugin, 44)));
        // NOTHING IS PUT BEFORE THE PERSON, and each is answered the host's own refusal: exactly what a broker
        // process answers (`what_no_terminals_view_asked_for_is_refused_and_put_before_nobody`).
        let nothing = Vec::<String>::new;
        assert_eq!(
            came,
            [
                ("present", (nothing(), not_shown("r1"))),
                ("ask", (nothing(), nobody_is_here_to("be asked: Really?"))),
                (
                    "pick_files",
                    (
                        nothing(),
                        nobody_is_here_to("choose a file: name it on the command line")
                    )
                ),
                (
                    "save_file",
                    (
                        nothing(),
                        nobody_is_here_to("say where to keep the file: name the place with -o")
                    )
                ),
            ]
        );
    }

    #[test]
    fn with_a_broker_of_its_own_a_plugin_asked_by_another_of_its_own_accord_puts_nothing_before_anybody(
    ) {
        // HOW IT IS REACHED WITHOUT THE PERSON OPENING THE APP: another app's plugin, in a task of its own (no
        // view's request is behind it), asks shop's plugin something, as the landing page's plugin asks every
        // listed app's for its card; shop's plugin, serving THAT, presents its view and asks its question.
        let (mut driver, plugin, _view, _home) = at_its_own_screen("own-nobody-via");
        let mall = a_mall(&mut driver);
        mall.will_say(Envelope {
            instance: mall.instance(),
            request: 5,
            to: "shop".to_string(),
            method: "card".to_string(),
            ..Envelope::default()
        });
        driver.broker.notify("mall", "poke", vec![]);
        driver.settle();
        let asked = plugin.got().last().unwrap().clone();
        assert_eq!(
            (asked.method.as_str(), asked.from.as_str()),
            ("card", "mall")
        );
        let mut came = Vec::new();
        the_plugin_presents(&mut driver, &plugin, Some(asked.request), "r1", 41);
        came.push(("present", came_of(&mut driver, &plugin, 41)));
        the_plugin_asks(&mut driver, &plugin, Some(asked.request), 42);
        came.push(("ask", came_of(&mut driver, &plugin, 42)));
        let nothing = Vec::<String>::new;
        assert_eq!(
            came,
            [
                ("present", (nothing(), not_shown("r1"))),
                ("ask", (nothing(), nobody_is_here_to("be asked: Really?"))),
            ]
        );
    }

    #[test]
    fn with_a_broker_of_its_own_what_its_view_asked_for_is_put_before_its_person() {
        // THE CONTROL: the same four, made while the plugin serves a request the person's own view made and
        // that is still open. Each is put before the person at the one terminal, as it always was.
        let (mut driver, plugin, view, _home) = at_its_own_screen("own-asked");
        let serving = Some(the_view_asks(&mut driver, &plugin, &view, 0));
        let mut came = Vec::new();
        the_plugin_presents(&mut driver, &plugin, serving, "r1", 51);
        came.push(("present", came_of(&mut driver, &plugin, 51)));
        the_plugin_asks(&mut driver, &plugin, serving, 52);
        came.push(("ask", came_of(&mut driver, &plugin, 52)));
        let (pick, save) = ((options(true),), ("report.pdf".to_string(),));
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            53,
            "pick_files",
            &pick,
        );
        came.push(("pick_files", came_of(&mut driver, &plugin, 53)));
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            54,
            "save_file",
            &save,
        );
        came.push(("save_file", came_of(&mut driver, &plugin, 54)));
        // (The view is shown: the plugin is told. A question's answer is the person's: the plugin waits for it.)
        let waits = Vec::<String>::new;
        let before = |what: &str| vec![what.to_string()];
        assert_eq!(
            came,
            [
                ("present", (before("shop's view, for r1"), before("ok: []"))),
                ("ask", (before("the question \"Really?\""), waits())),
                (
                    "pick_files",
                    (before("the question \"add to @alice\""), waits())
                ),
                (
                    "save_file",
                    (before("the question \"where to keep a file\""), waits())
                ),
            ]
        );
    }

    #[test]
    fn with_a_broker_of_its_own_yes_given_beforehand_answers_no_question_that_no_view_asked_for() {
        // `psicl open --yes --private`: the person's word, given beforehand, for what THEY ask for.
        let (mut driver, plugin, view, _home) = at_its_own_screen("own-yes");
        driver.terminal(0).unattended = Some(Unattended { approve: true });
        // A plugin that merely runs asks a question of its own wording: `--yes` does not answer it.
        the_plugin_asks(&mut driver, &plugin, None, 61);
        assert_eq!(
            came_of(&mut driver, &plugin, 61),
            (Vec::new(), nobody_is_here_to("be asked: Really?")),
            "nobody's question is not answered with the first choice"
        );
        // The same question inside the view's own open request: answered by `--yes`, as it always was.
        let serving = the_view_asks(&mut driver, &plugin, &view, 0);
        the_plugin_asks(&mut driver, &plugin, Some(serving), 62);
        assert_eq!(
            came_of(&mut driver, &plugin, 62),
            (Vec::new(), vec!["ok: [0, 0, 0, 0]".to_string()])
        );
    }

    #[test]
    fn a_push_says_the_block_the_clients_state_is_of_when_there_is_one_and_a_session() {
        // The session's floor (its own last write, --at-least-block) and
        // what the node told it of on the event socket: the higher.
        assert_eq!(push_after(58, 0, true), Some(58));
        assert_eq!(push_after(58, 61, true), Some(61));
        assert_eq!(push_after(0, 61, true), Some(61));
        // Nothing known yet: the push names no block.
        assert_eq!(push_after(0, 0, true), None);
        // No account's session at the node: it would refuse `after` (401).
        assert_eq!(push_after(58, 61, false), None);
    }

    /// The node's reply to a push at `block`: in block 70, or `outcome`
    /// with the trace's error.
    fn reply(outcome: &str, error: Option<&str>) -> crate::node::PushReply {
        let applied = outcome == "ok";
        crate::node::PushReply {
            level: if outcome == "trial_failed" {
                "speculative"
            } else {
                "block"
            }
            .to_string(),
            outcome: outcome.to_string(),
            id: "ab".to_string(),
            head: None,
            block: applied.then(|| crate::node::PushBlock {
                number: 70,
                id: "7a".repeat(32),
            }),
            trace: (outcome != "expired").then(|| {
                serde_json::from_value(serde_json::json!({ "actionTraces": [], "error": error }))
                    .unwrap()
            }),
            error: error.map(str::to_string),
            refusal: None,
        }
    }

    /// The id of the transaction these tests' pushes are of: 32 bytes.
    const AB: [u8; 32] = [0xab; 32];

    fn kind_and_text(result: Result<Vec<u8>>) -> (String, String) {
        let text = format!("{:#}", result.expect_err("a failure"));
        let (kind, words) = psibase_client_plugin::failure_parts(&text);
        (kind.to_string(), words.to_string())
    }

    #[test]
    fn a_refusal_is_a_refusal_and_not_tried_is_said_as_that() {
        use crate::node::PushAnswer;
        let key = "Authorization for alice -> ";
        // (Each of a transaction the broker said nothing of whose its
        // actions are: what its plugin is handed of answers is the tests'
        // below.)
        let outcome_of = |pushed, txid: [u8; 32], key: &str| {
            super::outcome_of(pushed, txid, key, &OwnActions::default())
        };
        let stamp = psibase_client_plugin::stamp::Stamp {
            number: 70,
            id: "7a".repeat(32),
        };
        // Applied: the receipt, and the block the node named, with its id.
        let (result, applied) = outcome_of(Ok(PushAnswer::Answered(reply("ok", None))), AB, key);
        // (The id is the 32 bytes the transaction was signed under, and not a text of them.)
        let receipt: host::Applied = psio::from_pssz(&result.unwrap()).unwrap();
        assert_eq!((receipt.id, receipt.block), (Some(AB), Some(stamp.clone())));
        assert_eq!(applied, Some(LastApplied { block: stamp }));
        // Refused by a service in the trial: its own sentence, kind `chain`; nothing applied.
        let (result, applied) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "trial_failed",
                Some("insufficient balance"),
            ))),
            AB,
            key,
        );
        assert_eq!(
            kind_and_text(result),
            (kind::CHAIN.to_string(), "insufficient balance".to_string())
        );
        assert_eq!(applied, None);
        // Failed when a block applied it: the block's error, never a receipt.
        let (result, applied) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "failed",
                Some("insufficient balance"),
            ))),
            AB,
            key,
        );
        assert_eq!(
            kind_and_text(result),
            (kind::CHAIN.to_string(), "insufficient balance".to_string())
        );
        assert_eq!(applied, None);
        // Expired: the node's words.
        let (result, applied) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "expired",
                Some("The transaction expired before it was in a block."),
            ))),
            AB,
            key,
        );
        assert_eq!(
            kind_and_text(result),
            (
                kind::CHAIN.to_string(),
                "The transaction expired before it was in a block.".to_string()
            )
        );
        assert_eq!(applied, None);
        // "ok" of a trial is NOT applied: no receipt is made of it.
        let mut passed = reply("ok", None);
        (passed.level, passed.block) = ("speculative".to_string(), None);
        let (result, applied) = outcome_of(Ok(PushAnswer::Answered(passed)), AB, key);
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
        assert_eq!(applied, None);
        // Not tried: the node's words, kind `host`, and it says that nothing was applied.
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        let (result, applied) = outcome_of(Ok(PushAnswer::NotTried(said.to_string())), AB, key);
        let (kind_word, words) = kind_and_text(result);
        assert_eq!(kind_word, kind::HOST);
        assert!(
            words.contains(said) && words.contains("nothing was applied"),
            "{words}"
        );
        assert_eq!(applied, None);
        // REFUSED BY THE NODE (status 500): the service's own sentence, with
        // no service name before it, kind `chain`; nothing applied.
        let refused = |action: &str, cause: &str, bytes: &str, text: &str| {
            PushAnswer::Refused(
                crate::refusal::Refusal::read(&crate::refusal::answer(cause, action, bytes, text))
                    .unwrap(),
            )
        };
        let credit = r#","actionIndex":1,"service":"tokens","method":"credit""#;
        let (result, applied) = outcome_of(
            Ok(refused(credit, "service", "00", "insufficient balance")),
            AB,
            key,
        );
        assert_eq!(
            kind_and_text(result),
            (kind::CHAIN.to_string(), "insufficient balance".to_string())
        );
        assert_eq!(applied, None);
        // The node's own cause: the sentence of its code.
        let (result, _) = outcome_of(Ok(refused(credit, "node", "01000000", "timeout")), AB, key);
        assert_eq!(
            kind_and_text(result),
            (
                kind::CHAIN.to_string(),
                "The transaction took too long to run.".to_string()
            )
        );
        // Outside an action: Transact's refusal of the key, and the payer's fuel.
        let (result, _) = outcome_of(
            Ok(refused(
                "",
                "service",
                "00",
                "Authorization for alice -> auth-sig failed",
            )),
            AB,
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::KEY_REPLACED);
        let (result, _) = outcome_of(
            Ok(refused(
                "",
                "service",
                "00",
                "alice has insufficient resource balance",
            )),
            AB,
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::OUT_OF_FUEL);
        // A sequence that was used: said as "signed elsewhere".
        let used = refused("", "service", "00", "transaction sequence 5 is not above the last of alice, 9: this or a later transaction of the account was applied");
        assert_eq!(sequence_refusal_of(&Ok(refused("", "service", "00", "transaction sequence 5 is not above the last of alice, 9: this or a later transaction of the account was applied"))), Some(9));
        let (result, _) = outcome_of(Ok(used), AB, key);
        assert_eq!(
            kind_and_text(result),
            (kind::CHAIN.to_string(), SIGNED_ELSEWHERE.to_string())
        );
        // The kinds that were told apart before still are.
        let (result, _) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "trial_failed",
                Some("Authorization for alice -> auth-sig failed"),
            ))),
            AB,
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::KEY_REPLACED);
        let (result, _) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "trial_failed",
                Some("alice has insufficient resource balance"),
            ))),
            AB,
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::OUT_OF_FUEL);
        // The node ended the wait itself: sent, and not known.
        let (result, _) = outcome_of(
            Err(anyhow!(
                "the block the transaction was in was not published (503 Service Unavailable)"
            )),
            AB,
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
        let (result, _) = outcome_of(Err(anyhow!("connection reset")), AB, key);
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
    }

    // -----------------------------------------------------------------
    // What a plugin's own actions answered ([`OwnActions`];
    // gofractally/psibase#3303). The node's replies are made by hand
    // (`crate::node::tests::a_root`): no reply of a node is kept here.

    /// APPLIED: the plugin that submitted is handed what the actions IT
    /// added answered, by the positions the broker said, and the answer of
    /// no other action of the transaction (the second of the three here
    /// is not among the broker's positions: another plugin's).
    #[test]
    fn the_plugin_is_handed_the_answers_of_the_actions_it_added_and_of_no_other() {
        use crate::node::tests::{a_root, applied_with};
        let whose = OwnActions {
            actions: 3,
            own: Some(vec![0, 2]),
        };
        let (result, _) = outcome_of(
            Ok(crate::node::PushAnswer::Answered(applied_with(a_root(&[
                b"zero", b"one", b"two",
            ])))),
            AB,
            "Authorization for alice -> ",
            &whose,
        );
        let receipt: host::Applied = psio::from_pssz(&result.unwrap()).unwrap();
        assert_eq!(
            receipt.answers,
            Some(vec![b"zero".to_vec(), b"two".to_vec()])
        );
    }

    /// A broker that did not say which actions are the plugin's own: no
    /// answers are handed on, though the node's reply has every action's.
    #[test]
    fn with_no_word_of_the_broker_on_whose_the_actions_are_no_answers_are_handed_on() {
        use crate::node::tests::{a_root, applied_with};
        let whose = OwnActions {
            actions: 3,
            own: None,
        };
        assert_eq!(
            whose.answers(&applied_with(a_root(&[b"zero", b"one", b"two"]))),
            None
        );
    }

    /// The log's line of an applied transaction says how many answers the
    /// plugin is handed and how long each is, and has no answer in it.
    #[test]
    fn the_log_says_how_long_each_answer_handed_on_is_and_not_what_it_is() {
        use crate::node::tests::{a_root, applied_with};
        let whose = OwnActions {
            actions: 3,
            own: Some(vec![0, 2]),
        };
        let reply = applied_with(a_root(&[b"zero", b"", b"secret"]));
        assert_eq!(
            whose.said(&reply, &whose.answers(&reply)),
            "Actions pushed: 3; the submitting plugin's own: [0, 2]; answers handed to it: 2, of [4, 6] bytes"
        );
    }

    /// Where no answers are handed on, the line says so and what the
    /// node's reply looked like, by names and lengths: a reply whose one
    /// top-level trace is not Transact's run of the transaction, and a
    /// good reply for a transaction the broker said nothing of.
    #[test]
    fn where_no_answers_are_handed_on_the_log_says_the_form_of_the_reply_and_nothing_it_holds() {
        use crate::node::tests::{a_root, applied_with};
        let returned = psio::to_pssz(&vec![b"zero".to_vec(), b"secret".to_vec()]).len();
        let good = applied_with(a_root(&[b"zero", b"secret"]));
        let mut another = a_root(&[b"zero", b"secret"]);
        another.action.sender = AccountNumber::from_exact("alice").unwrap();
        let another = applied_with(another);
        let (said, unsaid) = (
            OwnActions {
                actions: 2,
                own: Some(vec![0, 1]),
            },
            OwnActions {
                actions: 2,
                own: None,
            },
        );
        assert_eq!(
            [
                said.said(&another, &said.answers(&another)),
                unsaid.said(&good, &unsaid.answers(&good))
            ],
            [
                format!("Actions pushed: 2; the submitting plugin's own: [0, 1]; answers handed to it: none (the node's reply: level `block`, outcome `ok`, top-level action traces: `alice` to `transact` returned {returned} bytes and has 4 inner traces)"),
                format!("Actions pushed: 2; the submitting plugin's own: not said by the broker; answers handed to it: none (the node's reply: level `block`, outcome `ok`, top-level action traces: `` to `transact` returned {returned} bytes and has 4 inner traces)")
            ]
        );
    }

    // -----------------------------------------------------------------
    // The user's own files ([`crate::files`])

    /// A plugin asks the host something while it serves `serving`, as its
    /// request `number`.
    pub(crate) fn asks_host<T: psio::pssz::PsszPack<psio::Pssz>>(
        driver: &mut Driver,
        plugin: &Fake,
        app: &str,
        serving: Option<u64>,
        number: u64,
        method: &str,
        arguments: &T,
    ) {
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: HOST.to_string(),
            method: method.to_string(),
            body: psio::to_pssz(arguments),
            on_behalf_of: serving,
            ..Envelope::default()
        });
        driver.broker.notify(app, "poke", vec![]);
        driver.settle();
    }

    #[track_caller]
    pub(crate) fn answer_of<
        T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>,
    >(
        plugin: &Fake,
        number: u64,
    ) -> T {
        let replies = plugin.replies(number);
        assert_eq!(replies.len(), 1, "answered once");
        assert_eq!(
            replies[0].0,
            psibase_client_plugin::envelope::OK,
            "{}",
            psio::from_pssz::<String>(&replies[0].1).unwrap_or_default()
        );
        psio::from_pssz(&replies[0].1).unwrap()
    }

    const NOT_CHOSEN: &str = "that is not a file you chose for this app";

    #[tokio::test]
    async fn evidence_is_attached_to_another_apps_transaction_by_the_plugin_whose_package_has_the_verifier_and_by_no_other(
    ) {
        // Mall's view asked mall's plugin, which opens ITS OWN transaction with its own action and asks shop's
        // plugin; shop's plugin attaches a claim of shop's own verify service (`SharedTransaction::evidence`).
        let (mut driver, shop, _one, _two, _home) = two_terminals("tx-prove");
        let mall = a_mall(&mut driver);
        driver
            .broker
            .set_allowed_verifiers("shop", vec![number("shop")]);
        driver
            .broker
            .set_allowed_verifiers("mall", vec![number("mall")]);
        let at_shop = the_mall_asks_the_shop(&mut driver, &mall, &shop, 1, 5);
        let at_mall = mall
            .got()
            .iter()
            .rev()
            .find(|e| e.method == "checkout")
            .unwrap()
            .request;
        let piece = |verify: &str| {
            vec![Evidence {
                verify_service: number(verify),
                claim: vec![7; 32],
                proof: vec![9; 40],
            }]
        };
        let action = || vec![an_action("receive", &[])];
        let open = |driver: &mut Driver, number: u64| -> u64 {
            asks_host(driver, &mall, "mall", Some(at_mall), number, "tx_open", &());
            let handle: u64 = answer_of(&mall, number);
            asks_host(
                driver,
                &mall,
                "mall",
                Some(at_mall),
                number + 1,
                "tx_add",
                &(handle, action()),
            );
            handle
        };

        // Shop's plugin, handed the transaction, attaches shop's own: taken.
        let handle = open(&mut driver, 10);
        // Handed no number, it is told the same one: the mall asked it.
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            19,
            "tx_callers",
            &(),
        );
        assert_eq!(answer_of::<Option<u64>>(&shop, 19), Some(handle));
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            20,
            "tx_prove",
            &(handle, piece("shop")),
        );
        assert_eq!(shop.replies(20)[0].0, psibase_client_plugin::envelope::OK);
        // Mall's plugin attaching shop's verifier ITSELF; shop attaching mall's, or a key verifier: refused.
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            21,
            "tx_prove",
            &(handle, piece("shop")),
        );
        assert!(
            refusal(&mall, 21).starts_with("shop is not a verify service of mall's"),
            "{}",
            refusal(&mall, 21)
        );
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            22,
            "tx_prove",
            &(handle, piece("mall")),
        );
        assert!(
            refusal(&shop, 22).starts_with("mall is not a verify service of shop's"),
            "{}",
            refusal(&shop, 22)
        );
        // (A key verifier: every one that the one table of them names.)
        for (n, key) in key_checkers().into_iter().enumerate() {
            let number = 230 + n as u64;
            asks_host(
                &mut driver,
                &shop,
                "shop",
                Some(at_shop),
                number,
                "tx_prove",
                &(handle, piece(key)),
            );
            assert!(
                refusal(&shop, number).contains("checks the signatures of accounts"),
                "{key}: {}",
                refusal(&shop, number)
            );
        }
        // A plugin that was not handed it (of its own accord, with the right number): refused.
        asks_host(
            &mut driver,
            &shop,
            "shop",
            None,
            24,
            "tx_prove",
            &(handle, piece("shop")),
        );
        assert!(
            refusal(&shop, 24).contains("its opener did not ask you"),
            "{}",
            refusal(&shop, 24)
        );
        // The opener submits: every action is mall's own and mall's view started it, so NOBODY IS ASKED; it
        // goes to be signed with its evidence. (This driver has no key: that is where it stops, and what says
        // it got there.)
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            25,
            "tx_submit",
            &(handle,),
        );
        assert!(
            driver.question(1).is_none() && driver.question(2).is_none(),
            "attached evidence needs no question"
        );
        assert!(
            refusal(&mall, 25).contains("no key for this account"),
            "{}",
            refusal(&mall, 25)
        );

        // THE TWO THAT CANNOT SHARE A TRANSACTION: attached evidence and the joiner's own ACTION. The
        // transaction then crosses apps and would have to be confirmed: with evidence it is refused, unasked.
        let handle = open(&mut driver, 30);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            40,
            "tx_prove",
            &(handle, piece("shop")),
        );
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            41,
            "tx_add",
            &(handle, vec![an_action("pay", &[])]),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            42,
            "tx_submit",
            &(handle,),
        );
        assert!(
            refusal(&mall, 42).contains("a transaction with evidence is one app's own"),
            "{}",
            refusal(&mall, 42)
        );
        assert!(driver.question(1).is_none());
        // Without the evidence the same transaction is one the user is asked about, as ever.
        let handle = open(&mut driver, 50);
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            60,
            "tx_add",
            &(handle, vec![an_action("pay", &[])]),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            61,
            "tx_submit",
            &(handle,),
        );
        // (Not refused: it waits to be shown to the user, who is asked.)
        assert!(mall.replies(61).is_empty());
    }

    #[tokio::test]
    async fn a_shared_transaction_is_signed_unasked_when_each_other_apps_plugin_said_the_user_allowed_its_action_and_asked_about_otherwise(
    ) {
        // gofractally/psibase#2463. Mall's view asked mall's plugin, which opens its own transaction with its own
        // action and asks shop's plugin; shop's plugin adds an action of shop's.
        let (mut driver, shop, _one, _two, _home) = two_terminals("tx-allowed");
        let mall = a_mall(&mut driver);
        let at_shop = the_mall_asks_the_shop(&mut driver, &mall, &shop, 1, 5);
        let at_mall = mall
            .got()
            .iter()
            .rev()
            .find(|e| e.method == "checkout")
            .unwrap()
            .request;
        let pay = || vec![an_action("pay", &[])];
        let open = |driver: &mut Driver, number: u64| -> u64 {
            asks_host(driver, &mall, "mall", Some(at_mall), number, "tx_open", &());
            let handle: u64 = answer_of(&mall, number);
            asks_host(
                driver,
                &mall,
                "mall",
                Some(at_mall),
                number + 1,
                "tx_add",
                &(handle, vec![an_action("receive", &[])]),
            );
            handle
        };
        // WITH shop's plugin's word (the user approved it in shop's own view, or shop holds a permission): the
        // terminal asks nothing and goes to sign. (This driver has no key: that is where it stops, and what
        // says it got there.)
        for (number, how) in [(10u64, host::Allowed::Once), (20, host::Allowed::Standing)] {
            let handle = open(&mut driver, number);
            asks_host(
                &mut driver,
                &shop,
                "shop",
                Some(at_shop),
                number + 2,
                "tx_add_allowed",
                &(handle, pay(), how as u8),
            );
            assert!(
                shop.replies(number + 2)
                    .iter()
                    .all(|reply| reply.0 != ERROR),
                "shop's word is taken"
            );
            asks_host(
                &mut driver,
                &mall,
                "mall",
                Some(at_mall),
                number + 3,
                "tx_submit",
                &(handle,),
            );
            assert!(
                driver.question(1).is_none() && driver.question(2).is_none(),
                "nobody is asked: the owning plugin's word is the consent"
            );
            assert!(
                refusal(&mall, number + 3).contains("no key for this account"),
                "{}",
                refusal(&mall, number + 3)
            );
        }
        // The mall's plugin cannot say it for shop: the word is refused from the opener, and what it adds is the mall's own.
        let handle = open(&mut driver, 30);
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            32,
            "tx_add_allowed",
            &(handle, pay(), 1u8),
        );
        assert!(
            refusal(&mall, 32).contains("adds its own actions plainly"),
            "{}",
            refusal(&mall, 32)
        );
        // WITHOUT the word the same transaction is one the user is asked about, as ever.
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            33,
            "tx_add",
            &(handle, pay()),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            34,
            "tx_submit",
            &(handle,),
        );
        // (Not refused and not signed: it waits to be shown to the user, who is asked.)
        assert!(mall.replies(34).is_empty());
    }

    #[tokio::test]
    async fn a_guarded_services_action_is_not_signed_as_a_joined_services_nor_under_its_permission_and_accounts_may_join(
    ) {
        // The same rule the browser's check keeps for an app's page (consent.ts; the broker's `guarded_refusal`).
        let (mut driver, shop, _one, _two, _home) = two_terminals("guarded");
        let mall = a_mall(&mut driver);
        let (packages, accounts) = (Fake::default(), Fake::default());
        assert!(driver
            .broker
            .add_plugin("packages", Box::new(packages.clone())));
        assert!(driver
            .broker
            .add_plugin("accounts", Box::new(accounts.clone())));
        driver.settle();
        let at_shop = the_mall_asks_the_shop(&mut driver, &mall, &shop, 1, 5);
        let at_mall = mall
            .got()
            .iter()
            .rev()
            .find(|e| e.method == "checkout")
            .unwrap()
            .request;
        // Mall's plugin asks the other two as it asked shop's.
        let asked = |driver: &mut Driver, to: &str, plugin: &Fake, number: u64| -> u64 {
            mall.will_say(Envelope {
                instance: mall.instance(),
                request: number,
                to: to.to_string(),
                method: "pay".to_string(),
                on_behalf_of: Some(at_mall),
                ..Envelope::default()
            });
            driver.broker.notify("mall", "poke", vec![]);
            driver.settle();
            plugin.got().last().unwrap().request
        };
        let at_packages = asked(&mut driver, "packages", &packages, 6);
        let at_accounts = asked(&mut driver, "accounts", &accounts, 7);
        let one = |method: &str| vec![an_action(method, &[])];
        // The action of the service accounts is the front of, as accounts' plugin adds it: the service is
        // named, by its number (`Transaction::add_for`).
        let fronted = || {
            vec![host::Action {
                method: psibase_client_plugin::method!("setCode"),
                data: vec![],
                service: Some(psibase_client_plugin::account!("setcode")),
            }]
        };
        let open = |driver: &mut Driver, number: u64| -> u64 {
            asks_host(driver, &mall, "mall", Some(at_mall), number, "tx_open", &());
            let handle: u64 = answer_of(&mall, number);
            asks_host(
                driver,
                &mall,
                "mall",
                Some(at_mall),
                number + 1,
                "tx_add",
                &(handle, one("receive")),
            );
            handle
        };
        // JOINED, a guarded service: refused, though its own plugin said the user allowed it. Nobody is asked.
        let handle = open(&mut driver, 10);
        asks_host(
            &mut driver,
            &packages,
            "packages",
            Some(at_packages),
            12,
            "tx_add_allowed",
            &(handle, one("install"), 1u8),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            13,
            "tx_submit",
            &(handle,),
        );
        assert_eq!(
            refusal(&mall, 13),
            "an action of packages is sent from its own page only, never from another app's"
        );
        assert!(driver.question(1).is_none() && driver.question(2).is_none());
        // JOINED, accounts, with the action of the service it fronts: goes to sign. (This driver has no key:
        // that is where it stops, and what says it got there.)
        let handle = open(&mut driver, 20);
        asks_host(
            &mut driver,
            &accounts,
            "accounts",
            Some(at_accounts),
            22,
            "tx_add_allowed",
            &(handle, fronted(), 1u8),
        );
        asks_host(
            &mut driver,
            &mall,
            "mall",
            Some(at_mall),
            23,
            "tx_submit",
            &(handle,),
        );
        assert!(
            refusal(&mall, 23).contains("no key for this account"),
            "{}",
            refusal(&mall, 23)
        );
        // UNDER A STANDING PERMISSION of a guarded service, accounts too: refused. Of another app's: goes to sign.
        for (plugin, app, serving, number, method) in [
            (&packages, "packages", at_packages, 30, "install"),
            (&accounts, "accounts", at_accounts, 31, "setAuthServ"),
        ] {
            asks_host(
                &mut driver,
                plugin,
                app,
                Some(serving),
                number,
                "submit_under",
                &(one(method), "kept".to_string()),
            );
            assert_eq!(
                refusal(plugin, number),
                format!("an action of {app} is never signed under a standing permission")
            );
        }
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            32,
            "submit_under",
            &(one("pay"), "kept".to_string()),
        );
        assert!(
            refusal(&shop, 32).contains("no key for this account"),
            "{}",
            refusal(&shop, 32)
        );
        // ON A CONFIRMATION: a transaction the person is asked about that holds an account-control service's
        // action is refused by the broker where it leaves, in one sentence, whoever is at the terminal: a
        // person, nobody, or a run with `--yes`. Three ways it comes to be asked about, each with packages
        // and with accounts in that place:
        //   plain    its plugin adds the action WITHOUT the word that the user allowed it; mall submits;
        //   mixed    its plugin adds it WITH the word, and shop's plugin adds one of shop's without; mall
        //            submits;
        //   serving  its plugin sends its own action with a plain `submit` while it serves mall's plugin.
        // WHY `waiting` IS READ, and not `question`: a transaction that reaches this host is kept in
        // `Driver::waiting` from the moment it arrives, and the question about it is put from there a step
        // later, once its actions are described. Nothing waits: nothing is asked about, signed or declined
        // here. (`question` is empty right after a submit whatever the broker handed over.)
        let outcome = |plugin: &Fake, number: u64| -> String {
            match plugin.replies(number).as_slice() {
                [] => "(not answered)".to_string(),
                [(method, body)] if method == ERROR => {
                    psio::from_pssz::<String>(body).unwrap_or_default()
                }
                replies => format!("{} answers, the first `{}`", replies.len(), replies[0].0),
            }
        };
        let (mut seen, mut expected) = (Vec::new(), Vec::new());
        let mut number = 100;
        for (who, unattended) in [
            ("a person", None),
            ("nobody", Some(false)),
            ("--yes", Some(true)),
        ] {
            driver.terminal(1).unattended = unattended.map(|approve| Unattended { approve });
            for (plugin, app, serving, added, service, own) in [
                (
                    &packages,
                    "packages",
                    at_packages,
                    one("install"),
                    "packages",
                    "install",
                ),
                (
                    &accounts,
                    "accounts",
                    at_accounts,
                    fronted(),
                    "setcode",
                    "setAuthServ",
                ),
            ] {
                for way in ["plain", "mixed", "serving"] {
                    number += 10;
                    let (answered, at, named) = if way == "serving" {
                        asks_host(
                            &mut driver,
                            plugin,
                            app,
                            Some(serving),
                            number,
                            "submit",
                            &(one(own),),
                        );
                        (plugin, number, app)
                    } else {
                        let handle = open(&mut driver, number);
                        if way == "plain" {
                            asks_host(
                                &mut driver,
                                plugin,
                                app,
                                Some(serving),
                                number + 2,
                                "tx_add",
                                &(handle, added.clone()),
                            );
                        } else {
                            asks_host(
                                &mut driver,
                                plugin,
                                app,
                                Some(serving),
                                number + 2,
                                "tx_add_allowed",
                                &(handle, added.clone(), 1u8),
                            );
                            asks_host(
                                &mut driver,
                                &shop,
                                "shop",
                                Some(at_shop),
                                number + 3,
                                "tx_add",
                                &(handle, one("pay")),
                            );
                        }
                        asks_host(
                            &mut driver,
                            &mall,
                            "mall",
                            Some(at_mall),
                            number + 4,
                            "tx_submit",
                            &(handle,),
                        );
                        (&mall, number + 4, service)
                    };
                    seen.push((who, app, way, outcome(answered, at), driver.waiting.len()));
                    expected.push((
                        who,
                        app,
                        way,
                        format!("an action of {named} is never signed on a confirmation: it is approved in a page of {app}"),
                        0,
                    ));
                }
            }
        }
        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn an_outside_host_is_contacted_only_from_the_users_list_which_the_terminal_asks_for_once_and_remembers(
    ) {
        let (mut driver, plugin, one, _two, home) = two_terminals("outside");
        driver.outside = Some(crate::outside::Client::plain());
        let (host, mut seen) = crate::outside::tests::serve(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nok".to_vec(),
        )
        .await;
        let request = host::OutsideRequest {
            method: "GET".into(),
            path: "/proof?block=7".into(),
            content_type: String::new(),
            body: vec![],
        };
        let list = || crate::outside::List::of(&Home(home.0.clone()), "c0ffee", "alice").list();
        let asked = |driver: &Driver| {
            driver
                .question(1)
                .map(|q| (q.app.clone(), q.title.clone(), q.lines.clone(), q.choices()))
        };

        // Of the plugin's own accord (a subscription's update, a timer, an event): no view asked. Refused, nobody is asked.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            20,
            "outside",
            &(host.clone(), request.clone()),
        );
        assert!(
            refusal(&plugin, 20)
                .starts_with("host: an outside host is contacted only for what a view asked"),
            "{}",
            refusal(&plugin, 20)
        );
        assert!(driver.question(1).is_none() && driver.question(2).is_none());

        // The view asked, and the host is not on the list: psicl's own question, at the terminal whose view asked.
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            21,
            "outside",
            &(host.clone(), request.clone()),
        );
        let (app, title, lines, choices) = asked(&driver).expect("the question");
        assert_eq!(
            (app.as_str(), title),
            ("shop", format!("Allow shop to contact {host}?"))
        );
        assert_eq!(
            lines[0],
            "It can send that host anything it knows about you here."
        );
        assert_eq!(choices, ["Allow, and remember", "Not now"]);
        assert!(driver.question(2).is_none() && plugin.replies(21).is_empty());
        // No: refused with the kind of its own, nothing is remembered, nothing was sent.
        driver.answer(1, Answer::Choice(1));
        assert_eq!(refusal(&plugin, 21), format!("not-allowed: shop may not contact {host}: it is not on your list of outside hosts. It can send that host anything it knows about you here."));
        assert!(list().is_empty() && seen.try_recv().is_err());

        // Asked again the next time; yes: on the list, and the request is made.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            22,
            "outside",
            &(host.clone(), request.clone()),
        );
        assert!(asked(&driver).is_some());
        driver.answer(1, Answer::Choice(0));
        for _ in 0..200 {
            if !plugin.replies(22).is_empty() {
                break;
            }
            driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(
            answer_of::<host::OutsideResponse>(&plugin, 22),
            host::OutsideResponse {
                status: 200,
                content_type: "text/plain".into(),
                body: b"ok".to_vec()
            }
        );
        assert!(seen
            .recv()
            .await
            .unwrap()
            .starts_with("GET /proof?block=7 HTTP/1.1\r\n"));
        assert_eq!(
            list()
                .iter()
                .map(|r| (r.app.as_str(), r.via.as_str(), r.host.as_str()))
                .collect::<Vec<_>>(),
            [("shop", "shop", host.as_str())]
        );

        // Remembered: not asked a second time.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            23,
            "outside",
            &(host.clone(), request.clone()),
        );
        assert!(driver.question(1).is_none());
        for _ in 0..200 {
            if !plugin.replies(23).is_empty() {
                break;
            }
            driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(answer_of::<host::OutsideResponse>(&plugin, 23).status, 200);

        // Exactly that host: another port of it is another host, and is asked about.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            24,
            "outside",
            &("outside.localhost:1".to_string(), request.clone()),
        );
        assert_eq!(
            asked(&driver).unwrap().1,
            "Allow shop to contact outside.localhost:1?"
        );
        driver.answer(1, Answer::Dismiss);
        assert!(refusal(&plugin, 24)
            .starts_with("not-allowed: shop may not contact outside.localhost:1"));

        // What is not a request to a named host is refused before anybody is asked.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            25,
            "outside",
            &("127.0.0.1:80".to_string(), request.clone()),
        );
        assert!(refusal(&plugin, 25).starts_with("host: an outside host is named, not numbered"));
        let put = host::OutsideRequest {
            method: "PUT".into(),
            ..request.clone()
        };
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            26,
            "outside",
            &(host.clone(), put),
        );
        assert!(refusal(&plugin, 26).starts_with("host: an outside request is a GET or a POST"));
        assert!(driver.question(1).is_none());

        // ANOTHER APP'S VIEW (mall's view asked mall's plugin, which asked shop's): shop's own allowance, given in
        // shop's view, does not apply. The question names both, and its yes is for that pairing only.
        let mall = a_mall(&mut driver);
        let through = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 5);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(through),
            27,
            "outside",
            &(host.clone(), request.clone()),
        );
        let (app, title, _, _) = asked(&driver).expect("asked for the pairing");
        assert_eq!(
            (app.as_str(), title),
            (
                "mall",
                format!("Allow mall, through shop, to contact {host}?")
            )
        );
        driver.answer(1, Answer::Choice(1));
        assert!(refusal(&plugin, 27).starts_with(&format!(
            "not-allowed: mall, through shop, may not contact {host}"
        )));
        assert_eq!(list().len(), 1);

        // Nobody to ask (a script, with `--yes` or without: that answers a plugin's questions, not this one): refused.
        for (number, approve) in [(28u64, true), (29, false)] {
            driver.terminal(1).unattended = Some(Unattended { approve });
            asks_host(
                &mut driver,
                &plugin,
                "shop",
                Some(serving),
                number,
                "outside",
                &("outside.localhost:2".to_string(), request.clone()),
            );
            assert!(
                refusal(&plugin, number)
                    .starts_with("not-allowed: shop may not contact outside.localhost:2"),
                "{}",
                refusal(&plugin, number)
            );
            assert!(driver.question(1).is_none());
        }
        // (What is on the list is still served there.)
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            30,
            "outside",
            &(host.clone(), request.clone()),
        );
        for _ in 0..200 {
            if !plugin.replies(30).is_empty() {
                break;
            }
            driver.step(Duration::from_millis(50)).await;
        }
        assert_eq!(answer_of::<host::OutsideResponse>(&plugin, 30).status, 200);
        assert_eq!(list().len(), 1, "nothing else was remembered");
    }

    fn options(multiple: bool) -> host::PickOptions {
        host::PickOptions {
            title: "add to @alice".to_string(),
            multiple,
            files: true,
            folders: true,
        }
    }

    #[test]
    fn a_plugin_reads_and_writes_only_what_the_user_chose_for_its_app_in_the_clients_chooser() {
        let (mut driver, plugin, one, _two, home) = two_terminals("files-chooser");
        let dir = std::fs::canonicalize(&home.0).unwrap().join("device");
        std::fs::create_dir_all(dir.join("site")).unwrap();
        std::fs::write(dir.join("a.txt"), b"abc").unwrap();
        std::fs::write(dir.join("secret.txt"), b"not chosen").unwrap();
        std::fs::write(dir.join("site/index.html"), b"<p>").unwrap();
        driver.terminal(1).can_present = true;
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);

        // Before anything was chosen there is nothing a plugin can read: no
        // service takes a path, and a number it makes up is refused.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            20,
            "read_file",
            &(12345u64, 0u64, 10u32),
        );
        assert_eq!(refusal(&plugin, 20), NOT_CHOSEN);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            21,
            "file_info",
            &(12345u64,),
        );
        assert_eq!(refusal(&plugin, 21), NOT_CHOSEN);

        // It asks for the user's files: the client's chooser is the question
        // open on the terminal whose view asked, and on no other.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            22,
            "pick_files",
            &(options(true),),
        );
        let question = driver
            .question(1)
            .expect("the chooser, at the terminal that asked");
        assert!(
            question.is_chooser() && question.app == "shop" && question.title == "add to @alice"
        );
        assert!(driver.question(2).is_none() && plugin.replies(22).is_empty());
        // The user chose a file and a folder there.
        driver.answer(
            1,
            Answer::Files(vec![dir.join("a.txt"), dir.join("site")], false),
        );
        let picked: Vec<host::Picked> = answer_of(&plugin, 22);
        assert_eq!(
            picked
                .iter()
                .map(|p| (p.name.as_str(), p.path.as_str(), p.size))
                .collect::<Vec<_>>(),
            [("a.txt", "a.txt", 3), ("index.html", "site/index.html", 3)]
        );
        // (What the plugin was told has no path of the device in it.)
        assert!(picked
            .iter()
            .all(|p| !p.path.contains("device") && !p.name.contains('/')));

        // What was chosen is read, in the pieces asked for.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            23,
            "read_file",
            &(picked[0].handle, 1u64, 100u32),
        );
        assert_eq!(answer_of::<Vec<u8>>(&plugin, 23), b"bc");
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            24,
            "read_file",
            &(picked[1].handle, 0u64, 100u32),
        );
        assert_eq!(answer_of::<Vec<u8>>(&plugin, 24), b"<p>");
        // A file beside it that was NOT chosen has no number: every other number is refused.
        for (number, handle) in [
            (25u64, picked[0].handle + 2),
            (26, picked[1].handle + 1),
            (27, 0),
        ] {
            asks_host(
                &mut driver,
                &plugin,
                "shop",
                Some(serving),
                number,
                "read_file",
                &(handle, 0u64, 100u32),
            );
            assert_eq!(refusal(&plugin, number), NOT_CHOSEN);
        }
        // Another app's plugin saying the same number is refused: the choice was for one app.
        let mall = a_mall(&mut driver);
        asks_host(
            &mut driver,
            &mall,
            "mall",
            None,
            30,
            "read_file",
            &(picked[0].handle, 0u64, 100u32),
        );
        assert_eq!(refusal(&mall, 30), NOT_CHOSEN);

        // The user leaves the chooser without choosing: an ordinary answer, nothing.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            31,
            "pick_files",
            &(options(false),),
        );
        driver.answer(1, Answer::Dismiss);
        assert!(answer_of::<Vec<host::Picked>>(&plugin, 31).is_empty());

        // Where a file is kept is chosen the same way, and only that is written.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            32,
            "save_file",
            &("report.pdf".to_string(),),
        );
        assert!(driver
            .question(1)
            .is_some_and(|question| question.is_chooser()));
        driver.answer(1, Answer::Files(vec![dir.join("report.pdf")], false));
        let kept: Option<host::Picked> = answer_of(&plugin, 32);
        let kept = kept.unwrap();
        assert_eq!(kept.name, "report.pdf");
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            33,
            "write_file",
            &(kept.handle, 0u64, b"%PDF".to_vec()),
        );
        assert_eq!(plugin.replies(33)[0].0, psibase_client_plugin::envelope::OK);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            34,
            "write_file",
            &(picked[0].handle, 0u64, b"x".to_vec()),
        );
        assert!(refusal(&plugin, 34).contains("chosen to be read"));
        asks_host(
            &mut driver,
            &mall,
            "mall",
            None,
            35,
            "write_file",
            &(kept.handle, 0u64, b"x".to_vec()),
        );
        assert_eq!(refusal(&mall, 35), NOT_CHOSEN);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            36,
            "finish_file",
            &(kept.handle,),
        );
        assert_eq!(std::fs::read(dir.join("report.pdf")).unwrap(), b"%PDF");
        assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"abc");
    }

    #[test]
    fn a_chooser_is_shown_only_at_a_screen_for_a_request_the_apps_own_view_started() {
        let (mut driver, plugin, one, _two, _home) = two_terminals("files-whose");
        driver.terminal(1).can_present = true;
        // Of the plugin's own accord (an event, a timer): nobody's terminal, so nobody is asked.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            20,
            "pick_files",
            &(options(true),),
        );
        let refused = as_error(refusal(&plugin, 20));
        assert!(refused.is_no_terminal(), "{refused:?}");
        assert!(driver.question(1).is_none() && driver.question(2).is_none());
        // While it serves ANOTHER app's request (mall's view asked mall, which asked shop): refused,
        // and no chooser comes up at the terminal the user is at.
        let mall = a_mall(&mut driver);
        let serving = the_mall_asks_the_shop(&mut driver, &mall, &plugin, 1, 5);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            21,
            "pick_files",
            &(options(true),),
        );
        assert!(refusal(&plugin, 21).contains("only for a request the app's own view started"));
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            22,
            "save_file",
            &("x".to_string(),),
        );
        assert!(refusal(&plugin, 22).contains("only for a request the app's own view started"));
        assert!(driver.question(1).is_none());
        // A terminal with no screen (a script): the host's own refusal, which says how to name a file.
        let serving = the_view_asks(&mut driver, &plugin, &one, 1);
        driver.terminal(1).can_present = false;
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            23,
            "pick_files",
            &(options(true),),
        );
        let refused = as_error(refusal(&plugin, 23));
        assert!(
            refused.is_no_terminal() && refused.text().contains("name it on the command line"),
            "{refused:?}"
        );
        // The terminal leaves with the chooser open: nobody chose anything.
        driver.terminal(1).can_present = true;
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            24,
            "pick_files",
            &(options(true),),
        );
        assert!(driver.question(1).is_some());
        driver.detach(1);
        assert!(as_error(refusal(&plugin, 24)).is_no_terminal());
    }

    #[test]
    fn files_named_on_the_command_line_are_chosen_by_the_user_and_answer_the_next_request_once() {
        let (mut driver, plugin, home) = a_driver("files-given", false);
        let dir = std::fs::canonicalize(&home.0).unwrap().join("device");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"abc").unwrap();
        std::fs::write(dir.join("b.txt"), b"defg").unwrap();
        // `psicl shop upload a.txt b.txt -o out/`
        driver.terminal(0).given_files = Some(vec![dir.join("a.txt"), dir.join("b.txt")]);
        driver.terminal(0).given_save = Some(dir.clone());
        // THEY ARE NAMED FOR THE REQUEST THE COMMAND MAKES. A plugin that serves no request (a task of its
        // own, while the command runs) and asks first is handed neither: both stay for the command's.
        let (pick, save) = ((options(true),), ("x.pdf".to_string(),));
        asks_host(&mut driver, &plugin, "shop", None, 18, "pick_files", &pick);
        asks_host(&mut driver, &plugin, "shop", None, 19, "save_file", &save);
        assert_eq!(
            (
                came_of(&mut driver, &plugin, 18).1,
                came_of(&mut driver, &plugin, 19).1,
                driver.term(0).given_files.is_some() && driver.term(0).given_save.is_some()
            ),
            (
                nobody_is_here_to("choose a file: name it on the command line"),
                nobody_is_here_to("say where to keep the file: name the place with -o"),
                true
            )
        );
        // The command's request, made as the app's view would (`crate::reflect::Plugin::call`).
        driver.stand_in("shop");
        driver.broker.request_as(
            &psibase_client_plugin::envelope::view_address("shop"),
            "shop",
            "cmd_upload",
            vec![],
        );
        driver.settle();
        let serving = Some(plugin.got().last().unwrap().request);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            20,
            "pick_files",
            &(options(true),),
        );
        // No chooser: the answer is what was named.
        assert!(driver.question(0).is_none());
        let picked: Vec<host::Picked> = answer_of(&plugin, 20);
        assert_eq!(
            picked
                .iter()
                .map(|p| (p.path.as_str(), p.size))
                .collect::<Vec<_>>(),
            [("a.txt", 3), ("b.txt", 4)]
        );
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            21,
            "read_file",
            &(picked[1].handle, 0u64, 2u32),
        );
        assert_eq!(answer_of::<Vec<u8>>(&plugin, 21), b"de");
        // Once: a second request finds nothing named, and nobody is at a screen.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            22,
            "pick_files",
            &(options(true),),
        );
        assert!(as_error(refusal(&plugin, 22)).is_no_terminal());
        // `-o <folder>`: in it, under the name the app proposes (of which only the name is taken).
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            23,
            "save_file",
            &("../../x/report.pdf".to_string(),),
        );
        let kept: Option<host::Picked> = answer_of(&plugin, 23);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            24,
            "write_file",
            &(kept.as_ref().unwrap().handle, 0u64, b"%PDF".to_vec()),
        );
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            25,
            "finish_file",
            &(kept.unwrap().handle,),
        );
        assert_eq!(std::fs::read(dir.join("report.pdf")).unwrap(), b"%PDF");
        // Two were named where one is asked for: refused, not cut down.
        driver.terminal(0).given_files = Some(vec![dir.join("a.txt"), dir.join("b.txt")]);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            serving,
            26,
            "pick_files",
            &(options(false),),
        );
        assert!(refusal(&plugin, 26).contains("one is asked for, and 2 were named"));
    }

    // -----------------------------------------------------------------
    // What accounts are called (`account_names`, `account_of`)

    /// The cases every host is held to: the SDK's played host and the
    /// browser's host read the same file.
    const NAME_VECTORS: &str =
        include_str!("../../psibase_client_plugin/tests/data/host-account-names.json");

    /// A runtime that is entered and never run: the driver's read of the
    /// node is a task that never starts. Nothing here reaches a node, and
    /// the test says what the node answers ([`node_answers`]).
    fn never_run() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
    }

    /// The plugin of one more app on the driver.
    fn plugin_of(driver: &mut Driver, app: &str) -> Fake {
        let plugin = Fake::default();
        assert!(driver.broker.add_plugin(app, Box::new(plugin.clone())));
        driver.settle();
        plugin
    }

    /// The node answers every request for names that waits, from `rows`
    /// (what it says for a number; none: it has no row). The requests it
    /// was made: (the app they are for, the numbers, the block to read at).
    fn node_answers(
        driver: &mut Driver,
        rows: &HashMap<u64, String>,
    ) -> Vec<(String, Vec<u64>, u32)> {
        let mut waiting: Vec<u64> = driver.naming.keys().copied().collect();
        waiting.sort();
        let mut asked = Vec::new();
        for id in waiting {
            let naming = &driver.naming[&id];
            asked.push((naming.app.clone(), naming.numbers.clone(), naming.at_least));
            let said = naming
                .numbers
                .iter()
                .map(|number| rows.get(number).cloned())
                .collect();
            driver.handle(Msg::Names { id, said: Ok(said) });
        }
        driver.settle();
        asked
    }

    #[test]
    fn the_driver_answers_every_case_of_the_shared_name_vectors() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let vectors: serde_json::Value = serde_json::from_str(NAME_VECTORS).unwrap();
        let number = |digits: &serde_json::Value| digits.as_str().unwrap().parse::<u64>().unwrap();
        let mut calls = 0;
        for (n, case) in vectors["cases"].as_array().unwrap().iter().enumerate() {
            let (mut driver, _shop, _home) = a_driver(&format!("names-{n}"), false);
            let mut plugins: HashMap<String, Fake> = HashMap::new();
            let mut rows: HashMap<u64, String> = HashMap::new();
            for (at, step) in case["steps"].as_array().unwrap().iter().enumerate() {
                let what = format!("{}: step {at}", case["name"]);
                if let Some(node) = step.get("node") {
                    for row in node.as_array().unwrap() {
                        match row["said"].as_str() {
                            Some(said) => rows.insert(number(&row["number"]), said.to_string()),
                            None => rows.remove(&number(&row["number"])),
                        };
                    }
                    continue;
                }
                calls += 1;
                let app = step["app"].as_str().unwrap();
                if !plugins.contains_key(app) {
                    let plugin = plugin_of(&mut driver, app);
                    plugins.insert(app.to_string(), plugin);
                }
                let plugin = plugins[app].clone();
                let request = 100 + at as u64;
                // What the node is asked for this call: each entry one request, for this app.
                let asked: Vec<(String, Vec<u64>, u32)> = step["asked"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|batch| {
                        let numbers = batch.as_array().unwrap().iter().map(number).collect();
                        (app.to_string(), numbers, 0)
                    })
                    .collect();
                if let Some(numbers) = step.get("names") {
                    let numbers: Vec<u64> =
                        numbers.as_array().unwrap().iter().map(number).collect();
                    asks_host(
                        &mut driver,
                        &plugin,
                        app,
                        None,
                        request,
                        "account_names",
                        &(numbers,),
                    );
                    assert_eq!(node_answers(&mut driver, &rows), asked, "{what}");
                    if step["refused"] == true {
                        let why = psibase_client_plugin::Error::new(refusal(&plugin, request));
                        assert_eq!(why.kind(), kind::HOST, "{what}: {why}");
                        assert!(!why.is_unknown_method(), "{what}: a plain failure");
                    } else {
                        let answer: Vec<String> = step["answer"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|name| name.as_str().unwrap().to_string())
                            .collect();
                        assert_eq!(answer_of::<Vec<String>>(&plugin, request), answer, "{what}");
                    }
                } else {
                    let spelling = step["of"].as_str().unwrap().to_string();
                    asks_host(
                        &mut driver,
                        &plugin,
                        app,
                        None,
                        request,
                        "account_of",
                        &(spelling,),
                    );
                    assert_eq!(node_answers(&mut driver, &rows), asked, "{what}");
                    let found = Some(number(&step["number"])).filter(|_| step["found"] == true);
                    assert_eq!(answer_of::<Option<u64>>(&plugin, request), found, "{what}");
                }
                assert!(driver.naming.is_empty(), "{what}: nothing waits any more");
            }
        }
        // The file was read as written: a step that was not read would be a call not made.
        assert!(calls >= 55, "every call of the file was made ({calls})");
    }

    #[test]
    fn a_name_is_read_at_the_sessions_floor_and_a_node_that_cannot_be_read_fails_the_call() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, _home) = a_driver("names-floor", false);
        let spelling = "a-very-long-account-name".to_string();
        let long = names::typed_number(&spelling).unwrap();
        let rows = HashMap::from([(long, spelling.clone())]);
        let once_at_77 = [("shop".to_string(), vec![long], 77)];
        // The session's own last transaction: no read of it is answered below that block.
        driver.last_applied = Some(LastApplied {
            block: psibase_client_plugin::stamp::Stamp {
                number: 77,
                id: String::new(),
            },
        });
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            1,
            "account_of",
            &(spelling.clone(),),
        );
        assert_eq!(node_answers(&mut driver, &rows), once_at_77);
        assert_eq!(answer_of::<Option<u64>>(&plugin, 1), Some(long));

        // The node cannot be read: the call fails with what went wrong, and nothing waits or is kept.
        let names_of = (vec![long],);
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            2,
            "account_names",
            &names_of,
        );
        let id = *driver.naming.keys().next().expect("the node is asked");
        assert_eq!(driver.naming[&id].at_least, 77);
        driver.handle(Msg::Names {
            id,
            said: Err(anyhow!("the node is not there")),
        });
        driver.settle();
        assert!(refusal(&plugin, 2).contains("the node is not there"));
        assert!(driver.naming.is_empty());
        // An answer that comes for a call that is over is nobody's: not told, not kept.
        driver.handle(Msg::Names {
            id,
            said: Ok(vec![Some(spelling.clone())]),
        });
        driver.settle();
        assert_eq!(plugin.replies(2).len(), 1);
        assert_eq!(driver.names.kept("shop"), 0);
        // An answer of the node that is not one entry for the one number asked: a failure too.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            3,
            "account_names",
            &names_of,
        );
        let id = *driver
            .naming
            .keys()
            .next()
            .expect("the node is asked again");
        driver.handle(Msg::Names {
            id,
            said: Ok(vec![]),
        });
        driver.settle();
        let why = psibase_client_plugin::Error::new(refusal(&plugin, 3));
        assert_eq!(why.kind(), kind::HOST, "{why}");
        // Asked again, the node is asked again, and its answer is the call's.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            4,
            "account_names",
            &names_of,
        );
        assert_eq!(node_answers(&mut driver, &rows), once_at_77);
        assert_eq!(answer_of::<Vec<String>>(&plugin, 4), [spelling.clone()]);
        // Said with nobody to answer, nothing is read.
        let other = names::typed_number("another-long-name-12345").unwrap();
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            0,
            "account_names",
            &(vec![other],),
        );
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            0,
            "account_of",
            &(spelling,),
        );
        assert!(driver.naming.is_empty());
    }

    #[test]
    fn the_names_are_read_again_after_a_fork_and_when_the_socket_is_gone() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, _home) = a_driver("names-fork", false);
        let spelling = "a-very-long-account-name".to_string();
        let long = names::typed_number(&spelling).unwrap();
        let rows = HashMap::from([(long, spelling.clone())]);
        let mut request = 0;
        // How many requests the node is made when the plugin asks the name once more.
        let mut asked_again = |driver: &mut Driver| {
            request += 1;
            asks_host(
                driver,
                &plugin,
                "shop",
                None,
                request,
                "account_names",
                &(vec![long],),
            );
            let requests = node_answers(driver, &rows).len();
            assert_eq!(
                answer_of::<Vec<String>>(&plugin, request),
                [spelling.clone()]
            );
            requests
        };
        assert_eq!(asked_again(&mut driver), 1);
        assert_eq!(asked_again(&mut driver), 0);
        // A subscription that ends for another reason says nothing of the chain.
        driver.socket_event(events::Event::Ended {
            sub: 999,
            reason: failure(kind::HOST, "the service refused the query"),
        });
        assert_eq!(asked_again(&mut driver), 0);
        // The chain switched forks: an account's row may not be there any more.
        driver.socket_event(events::Event::Ended {
            sub: 999,
            reason: failure(kind::RESET, "the chain switched forks"),
        });
        assert_eq!(asked_again(&mut driver), 1);
        assert_eq!(asked_again(&mut driver), 0);
        // The socket is gone: what the node says on the next may be another branch's.
        driver.socket_event(events::Event::State(Connection::Reconnecting(
            "the connection closed".to_string(),
        )));
        assert_eq!(asked_again(&mut driver), 1);
        assert_eq!(asked_again(&mut driver), 0);
    }

    /// gofractally/psibase#2659: what the host knows of a block's time
    /// goes into every update, and where it knows none the update has none.
    #[test]
    fn an_update_says_its_blocks_time_where_the_host_knows_it() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, _home) = a_driver("update-time", false);
        const DAY: u32 = 1_766_102_400;
        let head = |block: u32| {
            events::Event::Head(Head {
                block,
                time: DAY + block,
            })
        };
        let updates = |plugin: &Fake| -> Vec<host::Update> {
            plugin
                .replies(1)
                .into_iter()
                .map(|(method, body)| {
                    assert_eq!(method, NEXT);
                    psio::from_pssz(&body).unwrap()
                })
                .collect()
        };
        let update =
            |block: u32, answer: Option<&[u8]>, events: &[&[u8]], time: Option<u32>| host::Update {
                block,
                answer: answer.map(<[u8]>::to_vec),
                events: events.iter().map(|e| e.to_vec()).collect(),
                time,
            };
        // The chain's head, asked for before the socket said anything:
        // block 0 (none yet), and no time.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            1,
            "subscribe",
            &(host::Query {
                content_type: host::HEAD.to_string(),
                body: Vec::new(),
            },),
        );
        let sub = driver.next_sub;
        let mut expected = vec![update(0, Some(b""), &[], None)];
        assert_eq!(updates(&plugin), expected);
        // The block moved on, with nothing in it for this subscription:
        // the time of the block's own event.
        driver.socket_event(head(44));
        driver.settle();
        expected.push(update(44, None, &[], Some(DAY + 44)));
        assert_eq!(updates(&plugin), expected);
        // Events of a block the host has heard nothing else of (the node
        // sends a transaction's while the block is being built): the time
        // the node said with them, not the head's.
        driver.socket_event(events::Event::Events {
            sub,
            block: 45,
            time: 1_800_000_045,
            bodies: vec![vec![1, 2]],
        });
        driver.settle();
        expected.push(update(45, None, &[&[1, 2]], Some(1_800_000_045)));
        assert_eq!(updates(&plugin), expected);
        // An answer says its block and not when that was. Of a block that
        // is not the head the host knows no time...
        driver.socket_event(events::Event::Answer {
            sub,
            block: 46,
            status: 200,
            body: b"{}".to_vec(),
            carried: None,
        });
        driver.settle();
        expected.push(update(46, Some(b"{}"), &[], None));
        assert_eq!(updates(&plugin), expected);
        // ...and of the head's block it has the head's.
        driver.socket_event(head(47));
        driver.settle();
        expected.push(update(47, None, &[], Some(DAY + 47)));
        driver.socket_event(events::Event::Answer {
            sub,
            block: 47,
            status: 200,
            body: b"{}".to_vec(),
            carried: None,
        });
        driver.settle();
        expected.push(update(47, Some(b"{}"), &[], Some(DAY + 47)));
        assert_eq!(updates(&plugin), expected);
        // A plugin that subscribes to the head now is told it with its time.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            2,
            "subscribe",
            &(host::Query {
                content_type: host::HEAD.to_string(),
                body: Vec::new(),
            },),
        );
        let (method, body) = plugin.replies(2).pop().unwrap();
        assert_eq!(method, NEXT);
        assert_eq!(
            psio::from_pssz::<host::Update>(&body).unwrap(),
            update(47, Some(b""), &[], Some(DAY + 47))
        );
    }

    #[test]
    fn the_accounts_services_answer_for_names_is_read_entry_by_entry_and_anything_else_fails() {
        let read = |text: &str| names_said(text.as_bytes());
        // A spelling, no row, and what is neither: no spelling.
        assert_eq!(
            read(r#"{"data":{"accountNames":["alice",null,5,["bob"],{"name":"bob"}]}}"#).unwrap(),
            [Some("alice".to_string()), None, None, None, None]
        );
        assert!(read(r#"{"data":{"accountNames":[]}}"#).unwrap().is_empty());
        for (answer, says) in [
            (
                r#"{"errors":[{"message":"no such field"}]}"#,
                "no such field",
            ),
            (r#"{"data":{"accountNames":"alice"}}"#, ""),
            (r#"{"data":null}"#, ""),
            ("<html>", ""),
        ] {
            let why = format!("{:#}", read(answer).expect_err(answer));
            assert_eq!(
                psibase_client_plugin::failure_parts(&why).0,
                kind::HOST,
                "{answer}: {why}"
            );
            assert!(why.contains(says), "{answer}: {why}");
        }
    }

    // -----------------------------------------------------------------
    // The broker's record of a transaction, and the transaction signed
    // for it, held to bytes

    /// The broker's records as every host reads them: each of `calls` is
    /// the body of a host call `submit`, and each names the case of
    /// `submits` that states its transaction's members.
    const SUBMIT_VECTORS: &str =
        include_str!("../../psibase_broker/tests/data/packed-submits.json");

    /// This crate's own file, in the same form: for each of those calls,
    /// the transaction the terminal signs for it.
    const SENDS_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/packed-sends.json");

    const SENDS_ABOUT: &str = "The transaction the terminal signs for each call of rust/psibase_broker/tests/data/packed-submits.json (its section calls: the body of the host call submit), packed (psibase::Transaction). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person reading this file and decides nothing. sender: the signed-in account, which sends every action. tapos: the transaction's header, the same for every row (a terminal takes it from the node's head; flags 2: the transaction is sequenced, and expiration is the sender's sequence number). sends: one row for each call, in the calls' order. name: the call's name there. transaction: the packed transaction: the call's actions in their order, each with its service's and its method's number as the record holds them, sent by sender. Its claims are empty here: the key's claim, and one for each piece of evidence, name the code a node says an account holds, and no node is asked. WRITTEN BY rust/psicl/src/driver.rs (UPDATE_VECTORS=1), whose test holds this file to what the driver makes.";

    fn hex_text(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn unhex(text: &str) -> Vec<u8> {
        assert!(text.len() % 2 == 0, "{text}");
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    }

    /// The header every row of the file is packed with.
    fn stated_tapos() -> psibase::Tapos {
        psibase::Tapos {
            expiration: TimePointSec::from_ticks(41),
            flags: psibase::Tapos::SEQUENCED_FLAG,
            refBlockIndex: 7,
            claimBudget: 0,
        }
    }

    /// `actions` under the stated header, packed: what a key signs the
    /// hash of once the claims are put in.
    fn packed_with(actions: Vec<psibase::Action>) -> Vec<u8> {
        psio::to_pssz(&Transaction {
            tapos: stated_tapos(),
            actions,
            claims: Vec::new(),
        })
    }

    /// EVERY CALL OF THE BROKER'S VECTORS, read as the driver reads the
    /// body of a `submit` ([`submit_said`]), gives the transaction this
    /// crate's file states for it, byte for byte: the actions are made by
    /// the driver's own function ([`actions_to_sign`], which `submit`
    /// calls), so a service's or a method's number that is not moved whole
    /// into what is signed fails here.
    ///
    /// THE SAME SEND BY ITS NAMES: the transaction made from the texts the
    /// vectors state for a person (each service's and each method's name
    /// turned to its number, as a host that carried names made it) is the
    /// same bytes, for every call.
    ///
    /// THE FILE IS WHAT THE DRIVER MAKES: it is written again only on
    /// purpose (`UPDATE_VECTORS=1`).
    #[test]
    fn the_transaction_signed_for_each_call_of_the_brokers_vectors_is_these_bytes() {
        let vectors: serde_json::Value = serde_json::from_str(SUBMIT_VECTORS).unwrap();
        let text = |value: &serde_json::Value| value.as_str().unwrap().to_string();
        let sender = number("alice");
        let submits = vectors["submits"].as_array().unwrap();
        let mut rows = Vec::new();
        for call in vectors["calls"].as_array().unwrap() {
            let name = text(&call["name"]);
            let said = submit_said(&unhex(&text(&call["packed"])))
                .unwrap_or_else(|why| panic!("{name}: {why}"));
            let signed = packed_with(actions_to_sign(sender, said.submit.actions));
            let stated = submits
                .iter()
                .find(|row| row["name"] == call["submit"])
                .unwrap_or_else(|| panic!("{name}: the submit it names is no case"));
            let by_names = packed_with(
                stated["actions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|action| psibase::Action {
                        sender,
                        service: AccountNumber::from_exact(&text(&action["serviceText"])).unwrap(),
                        method: text(&action["methodText"]).parse().unwrap(),
                        rawData: unhex(&text(&action["data"])).into(),
                    })
                    .collect(),
            );
            assert_eq!(hex_text(&signed), hex_text(&by_names), "{name}");
            rows.push(format!(
                "  {{\"name\": \"{name}\", \"transaction\": \"{}\"}}",
                hex_text(&signed)
            ));
        }
        let tapos = stated_tapos();
        let now = format!(
            "{{\n \"about\": \"{SENDS_ABOUT}\",\n \"sender\": \"{}\", \"senderText\": \"{sender}\",\n \"tapos\": {{\"expiration\": \"{}\", \"flags\": \"{}\", \"refBlockIndex\": \"{}\", \"claimBudget\": \"{}\"}},\n \"sends\": [\n{}\n ]\n}}\n",
            sender.value,
            tapos.expiration.ticks(),
            tapos.flags,
            tapos.refBlockIndex,
            tapos.claimBudget,
            rows.join(",\n")
        );
        if std::env::var("UPDATE_VECTORS").is_ok() {
            std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data")).unwrap();
            std::fs::write(SENDS_PATH, &now).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(SENDS_PATH).unwrap_or_default(),
            now,
            "run once with UPDATE_VECTORS=1 if the change is meant"
        );
    }

    /// A record a newer broker packed: a `SubmitCall` and one member more,
    /// which this reader does not know.
    fn a_newer_record(known: &SubmitCall) -> Vec<u8> {
        #[derive(psio::PsszPack)]
        struct Newer {
            from: AccountNumber,
            app: AccountNumber,
            origin: AccountNumber,
            root: u64,
            fuel: u32,
            own_view: bool,
            confirm: bool,
            joined: Vec<Joined>,
            submit: Submit,
            permission: Option<String>,
            under: Option<AccountNumber>,
            more: Option<u32>,
        }
        let known = known.clone();
        psio::to_pssz(&Newer {
            from: known.from,
            app: known.app,
            origin: known.origin,
            root: known.root,
            fuel: known.fuel,
            own_view: known.own_view,
            confirm: known.confirm,
            joined: known.joined,
            submit: known.submit,
            permission: known.permission,
            under: known.under,
            more: Some(7),
        })
    }

    /// THE BODY OF A `submit` IS THE RECORD IN ITS ONE FORM, OR NO
    /// TRANSACTION: the packed record reads as itself; bytes that are no
    /// record do not read; and bytes that READ as the record but are not
    /// the ones it packs to (a newer broker's, with a member this code
    /// does not know and would decide without) are refused in words.
    #[test]
    fn the_body_of_a_submit_is_the_record_in_its_one_form_or_no_transaction() {
        let record = SubmitCall {
            from: number("shop"),
            app: number("shop"),
            origin: number("mall"),
            root: 3,
            fuel: 0,
            own_view: false,
            confirm: true,
            joined: vec![Joined {
                service: number("tokens"),
                how: host::Allowed::Once as u8,
            }],
            submit: Submit {
                actions: actions_of(&["shop", "tokens"]),
                evidence: None,
                evidence_by: None,
                own: Some(vec![0]),
            },
            permission: Some("pay the rent".to_string()),
            under: None,
        };
        // (One comparison of the three: a fault in one reading does not
        // hide what became of the others.)
        assert_eq!(
            (
                submit_said(&psio::to_pssz(&record)),
                submit_said(&[0xff; 7]).is_err(),
                submit_said(&a_newer_record(&record)),
            ),
            (
                Ok(record.clone()),
                true,
                Err("the bytes are not the ones a transaction's record packs to".to_string()),
            )
        );
    }

    /// HOW A JOINED SERVICE'S ACTIONS WERE ALLOWED is written to the log in
    /// the library's own word for the record's number; a number that is no
    /// way this code knows is written as the number, and never as a word.
    #[test]
    fn how_a_joined_service_was_allowed_is_logged_in_the_librarys_word_or_as_the_number() {
        assert_eq!(
            [
                how_said(host::Allowed::Once as u8),
                how_said(host::Allowed::Standing as u8),
                how_said(0),
                how_said(9),
            ],
            ["once", "standing", "0", "9"]
        );
    }

    /// A TRANSACTION'S ID IS WRITTEN FOR A PERSON AND FOR THE LOG AS 64
    /// SMALL HEX LETTERS: two for each of its 32 bytes, in their order, a
    /// byte under 16 with its leading 0.
    #[test]
    fn a_transactions_id_is_written_as_two_small_hex_letters_for_each_byte() {
        let mut id = [0u8; 32];
        (id[0], id[1], id[2], id[31]) = (0x0a, 0xf0, 0x07, 0xff);
        assert_eq!(hex_of(&id), format!("0af007{}ff", "00".repeat(28)));
    }

    // -----------------------------------------------------------------
    // Which code checks a key: the host service `key_checkers`
    // (gofractally/psibase#3275). THE PLUGIN'S SIDE IS THE RUNTIME'S OWN
    // BINDING (`psibase_client_plugin::host::key_checkers`), run natively:
    // the method's name and the call's body are what it sends, and what
    // this host answers is read by it. Neither is written here.

    /// Shop's plugin as the plugins' runtime makes one. Its one method,
    /// `list`, asks the host through the runtime's binding and answers
    /// what it was handed.
    #[allow(dead_code)]
    mod asks_the_host {
        use psibase_client_plugin::{interface, Incoming, LocalFuture, Result};

        interface! {
            pub trait Api = "shop" {
                /// The node's list as the host handed it over.
                fn list() -> Vec<u8>;
            }
        }

        struct Shop;

        impl ApiHandler for Shop {
            async fn list(&self) -> Result<Vec<u8>> {
                psibase_client_plugin::host::key_checkers().await
            }
        }

        pub fn dispatcher(message: Incoming) -> LocalFuture<Result<Vec<u8>>> {
            Box::pin(async move { api_dispatch(&Shop, &message.method, &message.body).await })
        }
    }

    /// WHAT THE RUNTIME'S BINDING SENDS for the key checkers: shop's
    /// plugin, started in a runtime as new, is asked for its `list`, and
    /// this is the one envelope it sent. The call then waits in that
    /// runtime (this test's thread has it) for its answer
    /// ([`the_binding_reads`]).
    fn the_bindings_call() -> Envelope {
        use psibase_client_plugin::rt::testing as played;
        played::reset();
        played::login(asks_the_host::dispatcher, "alice", "shop", "c0ffee");
        played::sent();
        played::request(
            asks_the_host::dispatcher,
            "shop/view",
            1,
            "list",
            psio::to_pssz(&()),
        );
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        sent.remove(0)
    }

    /// WHAT THE PLUGIN HAS of the host's reply (`how`, `said`) to `call`:
    /// what the binding handed its `list`, which the plugin answered its
    /// own asker with: the bytes; or the failure whole, its kind and its
    /// words.
    fn the_binding_reads(
        call: &Envelope,
        how: &str,
        said: Vec<u8>,
    ) -> std::result::Result<Vec<u8>, String> {
        use psibase_client_plugin::rt::testing as played;
        played::reply(asks_the_host::dispatcher, call.request, how, said);
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let answer = sent.remove(0);
        if answer.method == OK {
            psio::from_pssz::<Vec<u8>>(&answer.body)
                .map_err(|_| "the plugin answered bytes that are not packed as bytes".to_string())
        } else {
            Err(psio::from_pssz::<String>(&answer.body).unwrap_or_default())
        }
    }

    /// Every request line a test's node got, and every request whole.
    type Lines = std::sync::Arc<std::sync::Mutex<Vec<String>>>;
    type Requests = std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>;

    /// A driver on a test's node (`play`: what it answers each request
    /// with), where alice is signed in AND THE NODE'S CLIENT HOLDS HER
    /// SESSION'S TOKEN, with shop's plugin.
    async fn a_driver_on(
        name: &str,
        play: impl Fn(&str, &[u8]) -> NodeSays + Send + 'static,
    ) -> (Driver, Fake, OwnHome, Lines, Requests) {
        let (mut driver, plugin, home) = a_driver(name, false);
        let (mut node, lines, requests) = crate::node::tests::node_playing(play).await;
        node.token = crate::node::Held::of(Some("alices-session".into()));
        driver.node = node;
        (driver, plugin, home, lines, requests)
    }

    /// A node's reply that is the list: status 200, said to be bytes, with
    /// `body` whatever it is.
    fn as_bytes(body: &[u8]) -> NodeSays {
        (
            "200 OK",
            "Content-Type: application/octet-stream\r\n".to_string(),
            body.to_vec(),
        )
    }

    /// Shop's plugin asks the host for the key checkers, as its request
    /// `number` (0: said with nobody to answer), AS THE RUNTIME'S BINDING
    /// ASKS: to whom, by which name and with which body is the binding's
    /// ([`the_bindings_call`]). What the plugin has of the answer
    /// ([`key_checkers_asked_with`]).
    async fn key_checkers_asked(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
    ) -> std::result::Result<Vec<u8>, String> {
        key_checkers_asked_with(driver, plugin, number, None).await
    }

    /// The same with `body` as the call's body, whatever it is (none: the
    /// binding's own). The driver runs until the plugin is answered, where
    /// there is somebody to answer, and the answer is the binding's to
    /// read ([`the_binding_reads`]): the bytes; or the failure whole, its
    /// kind and its words.
    async fn key_checkers_asked_with(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        body: Option<&[u8]>,
    ) -> std::result::Result<Vec<u8>, String> {
        let call = the_bindings_call();
        // (The broker's plugin here is a stand-in that says what it is
        // told to: it sends the binding's call under its own instance and
        // number, serving nobody's request.)
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: call.to.clone(),
            method: call.method.clone(),
            body: body.map_or_else(|| call.body.clone(), <[u8]>::to_vec),
            on_behalf_of: None,
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        let end = Instant::now() + Duration::from_secs(60);
        while number != 0 && plugin.replies(number).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        match plugin.replies(number).pop() {
            Some((how, said)) => the_binding_reads(&call, &how, said),
            None => Err("no answer".to_string()),
        }
    }

    /// How a plugin is told that the host got no list, before which way.
    const NOT_SAID: &str = "host: the node did not say which code checks a key";

    /// A CLIENT PLUGIN IS GIVEN THE NODE'S LIST OF KEY CHECKERS BY ONE
    /// REQUEST: `GET /common/checkers` at transact's host, asking for
    /// bytes, AS NOBODY, though alice is signed in and this client holds
    /// her token (the list is the same for everybody, and an answer that
    /// refuses it says nothing of her sign-in). The plugin is answered the
    /// body. THE FAULT: the session's token sent with it.
    #[tokio::test]
    async fn a_plugin_is_given_the_key_checkers_by_one_request_to_transacts_host_as_nobody() {
        use crate::checkers::tests::{checkers_answer, the_standard_checkers, CHECKERS_LINE};
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        let (mut driver, plugin, _home, lines, requests) = a_driver_on("checkers-asked", |_, _| {
            checkers_answer(&the_standard_checkers())
        })
        .await;
        let answered = key_checkers_asked(&mut driver, &plugin, 1).await;
        let head = requests
            .lock()
            .unwrap()
            .first()
            .map(|request| String::from_utf8_lossy(request).to_ascii_lowercase())
            .unwrap_or_default();
        assert_eq!(
            (
                answered,
                lines.lock().unwrap().clone(),
                head.contains("\r\nhost: transact.psibase.localhost"),
                head.contains("\r\naccept: application/octet-stream\r\n"),
                head.contains("authorization:"),
            ),
            (Ok(list), vec![CHECKERS_LINE.to_string()], true, true, false)
        );
    }

    /// THE BYTES ARE GIVEN AS THEY CAME: the host does not read the list,
    /// so a body that is no list (bytes that end within an entry; a page of
    /// text said to be bytes; an entry whose hash is 32 zero bytes, which a
    /// signing's reader refuses whole) goes to the plugin unchanged.
    /// THE FAULT: the list read by the host and packed again for the
    /// plugin (the plugin is then told what this host makes of the bytes,
    /// and of bytes it cannot read, nothing).
    #[tokio::test]
    async fn bytes_that_are_no_list_reach_the_plugin_as_the_node_gave_them() {
        use crate::checkers::tests::the_standard_checkers;
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        let mut zero_hash = list[..40].to_vec();
        zero_hash[8..].fill(0);
        let bodies = [
            list[..39].to_vec(),
            b"<html>sign in</html>".to_vec(),
            zero_hash,
        ];
        let (says, asked) = (bodies.clone(), std::sync::atomic::AtomicUsize::new(0));
        let (mut driver, plugin, _home, _, _) = a_driver_on("checkers-as-came", move |_, _| {
            let at = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            as_bytes(&says[at.min(says.len() - 1)])
        })
        .await;
        let mut answered = Vec::new();
        for number in 1..=3 {
            answered.push(key_checkers_asked(&mut driver, &plugin, number).await);
        }
        assert_eq!(answered, bodies.map(Ok));
    }

    /// NO BYTES, ANSWERED AS THE LIST, ARE AN ANSWER: the empty list, which
    /// is the node's to say (a network with no key checker). The node's
    /// 200 said to be bytes, with no body, reaches the plugin's binding as
    /// zero bytes. THE FAULT: no bytes made a failure of the call.
    #[tokio::test]
    async fn no_bytes_are_an_answer_the_empty_list() {
        let (mut driver, plugin, _home, _, _) =
            a_driver_on("checkers-none", |_, _| as_bytes(b"")).await;
        assert_eq!(
            key_checkers_asked(&mut driver, &plugin, 1).await,
            Ok(Vec::new())
        );
    }

    /// WHERE THE NODE GIVES NO LIST THE CALL FAILS, with the kind `host`,
    /// in the words every host says, and the words tell which way it is:
    /// another status with the node's own words (a node of before the
    /// change knows no such path); a status with no words; a 200 that is
    /// not said to be bytes, though its body is the list. THE FAULT: a
    /// failure answered as no bytes (the plugin would take a node that does
    /// not answer for a network with no key checker); the failure given
    /// the kind of a refused query of the plugin's own service.
    #[tokio::test]
    async fn where_the_node_gives_no_list_the_call_fails_with_the_kind_host_and_says_which_way() {
        use crate::checkers::tests::{no_such_path, the_standard_checkers};
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        let says: [NodeSays; 3] = [
            no_such_path(),
            ("503 Service Unavailable", String::new(), Vec::new()),
            ("200 OK", "Content-Type: text/html\r\n".to_string(), list),
        ];
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let (mut driver, plugin, _home, _, _) = a_driver_on("checkers-not-said", move |_, _| {
            let at = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            says[at.min(says.len() - 1)].clone()
        })
        .await;
        let mut answered = Vec::new();
        for number in 1..=3 {
            answered.push(key_checkers_asked(&mut driver, &plugin, number).await);
        }
        assert_eq!(
            answered,
            [
                Err(format!(
                    "{NOT_SAID} (404): The resource '/common/checkers' was not found"
                )),
                Err(format!("{NOT_SAID} (503)")),
                Err(format!("{NOT_SAID}: its answer is not bytes (text/html)")),
            ]
        );
    }

    /// A NODE THAT IS NOT REACHED: the call fails with the kind `host` and
    /// says that, with why. (Nothing listens where this driver's node is.)
    /// THE FAULT: told in the words a signing is told in.
    #[tokio::test]
    async fn where_the_node_is_not_reached_the_call_fails_and_says_so() {
        let (mut driver, plugin, _home) = a_driver("checkers-gone", false);
        let why = key_checkers_asked(&mut driver, &plugin, 1)
            .await
            .err()
            .unwrap_or_else(|| "it was answered bytes".to_string());
        assert!(
            why.starts_with(&format!("{NOT_SAID}: it was not reached (")) && why.ends_with(')'),
            "{why}"
        );
    }

    /// NOTHING IS KEPT: THE NODE IS ASKED AGAIN AT EVERY CALL. Between two
    /// calls the code of a checker account is replaced, as the node tells
    /// it: the second call is answered the new list, by a request of its
    /// own. THE FAULT: what one call was answered kept for the next.
    #[tokio::test]
    async fn the_key_checkers_are_asked_of_the_node_again_at_every_call() {
        use crate::checkers::tests::{checkers_answer, holds, P384_HOLDS, R1_HOLDS};
        let lists = [
            vec![holds(psibase::VERIFY_R1, R1_HOLDS)],
            vec![holds(psibase::VERIFY_R1, P384_HOLDS)],
        ];
        let (says, asked) = (lists.clone(), std::sync::atomic::AtomicUsize::new(0));
        let (mut driver, plugin, _home, lines, _) = a_driver_on("checkers-anew", move |_, _| {
            let at = asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            checkers_answer(&says[at.min(1)])
        })
        .await;
        let first = key_checkers_asked(&mut driver, &plugin, 1).await;
        let second = key_checkers_asked(&mut driver, &plugin, 2).await;
        assert_eq!(
            (first, second, lines.lock().unwrap().len()),
            (
                Ok(psio::to_pssz(&lists[0])),
                Ok(psio::to_pssz(&lists[1])),
                2
            )
        );
    }

    /// NOTHING OF THE CALL IS READ. The binding's call with another body in
    /// place of its own: the packed empty record (what the binding sends),
    /// zero bytes, bytes that are no record at all, a packed host and path,
    /// a packed token. Each call is answered the same list, by the same
    /// request to the same host. THE FAULT: the call's body read before it
    /// is answered (a body that is not the binding's then fails a call
    /// that has no arguments).
    #[tokio::test]
    async fn nothing_of_the_calls_body_is_read() {
        use crate::checkers::tests::{checkers_answer, the_standard_checkers, CHECKERS_LINE};
        let list = psio::to_pssz(&the_standard_checkers().to_vec());
        let (mut driver, plugin, _home, lines, requests) = a_driver_on("checkers-body", |_, _| {
            checkers_answer(&the_standard_checkers())
        })
        .await;
        let bodies = [
            psio::to_pssz(&()),
            Vec::new(),
            vec![0xff; 7],
            psio::to_pssz(&("evil.example".to_string(), "/common/tapos/head".to_string())),
            psio::to_pssz(&("alices-session".to_string(),)),
        ];
        let mut answered = Vec::new();
        for (at, body) in bodies.iter().enumerate() {
            let number = 1 + at as u64;
            answered.push(
                key_checkers_asked_with(&mut driver, &plugin, number, Some(body.as_slice())).await,
            );
        }
        let at_transact = requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| {
                String::from_utf8_lossy(request)
                    .to_ascii_lowercase()
                    .contains("\r\nhost: transact.psibase.localhost")
            })
            .count();
        assert_eq!(
            (answered, lines.lock().unwrap().clone(), at_transact),
            (vec![Ok(list); 5], vec![CHECKERS_LINE.to_string(); 5], 5)
        );
    }

    /// SAID WITH NOBODY TO ANSWER, NOTHING IS READ. (A call with somebody
    /// to answer is made after it and waited for: the node answers what it
    /// is asked in the order it is asked, so a request of the first would
    /// be there with the second's.) THE FAULT: the node asked for a
    /// notification, whose answer is nobody's.
    #[tokio::test]
    async fn said_with_nobody_to_answer_the_key_checkers_are_not_asked_for() {
        use crate::checkers::tests::{checkers_answer, the_standard_checkers};
        let (mut driver, plugin, _home, lines, _) = a_driver_on("checkers-nobody", |_, _| {
            checkers_answer(&the_standard_checkers())
        })
        .await;
        let nobody = key_checkers_asked(&mut driver, &plugin, 0).await;
        let somebody = key_checkers_asked(&mut driver, &plugin, 5).await;
        assert_eq!(
            (nobody, somebody.is_ok(), lines.lock().unwrap().len()),
            (Err("no answer".to_string()), true, 1)
        );
    }

    // -----------------------------------------------------------------
    // A page of a plugin's table: the host service `table_scan`. THE
    // PLUGIN'S SIDE IS THE RUNTIME'S OWN BINDING (the proxy of
    // `psibase_client_plugin::host`: `table_apply`, `table_scan`), run
    // natively: each call's name and body are what it sends, and what this
    // host answers is read by it. Neither is written here.

    /// Shop's plugin as the plugins' runtime makes one. `put` writes three
    /// rows of its table in one group; `page` reads the two rows after a
    /// key (none: from the table's start) and answers the page as the host
    /// handed it over.
    #[allow(dead_code)]
    mod reads_a_page {
        use psibase_client_plugin::page::{ScanConnection, ScanPage};
        use psibase_client_plugin::store::Write;
        use psibase_client_plugin::{host, interface, Incoming, LocalFuture, Result};

        const TABLE: &str = "Notes";

        interface! {
            pub trait Api = "shop" {
                /// Whether the three rows were written.
                fn put() -> bool;
                /// The page of two rows after `after`, as the host answered it.
                fn page(after: Option<Vec<u8>>) -> ScanConnection;
            }
        }

        struct Shop;

        impl ApiHandler for Shop {
            async fn put(&self) -> Result<bool> {
                let row = |key: &[u8], value: &[u8]| Write {
                    table: TABLE.to_string(),
                    key: key.to_vec(),
                    value: Some(value.to_vec()),
                    ..Write::default()
                };
                // (The first row is under the key of no bytes.)
                let rows = vec![row(&[], &[1]), row(&[0], &[2]), row(&[0xff, 0], &[3])];
                host::proxy().table_apply(rows).await
            }
            async fn page(&self, after: Option<Vec<u8>>) -> Result<ScanConnection> {
                let page = ScanPage {
                    after,
                    ..ScanPage::first(2)
                };
                host::proxy().table_scan(TABLE.to_string(), page).await
            }
        }

        pub fn dispatcher(message: Incoming) -> LocalFuture<Result<Vec<u8>>> {
            Box::pin(async move { api_dispatch(&Shop, &message.method, &message.body).await })
        }
    }

    /// Shop's plugin ([`reads_a_page`]) is asked `method` with `body`, as
    /// the request `number`. The one call its binding then sends is said to
    /// this driver's broker by the stand-in, under its own instance and the
    /// same number, and what this host answers is the binding's to read.
    /// The name of the host call the binding made, and what the plugin then
    /// answered its own asker: the packed result, or the failure's words.
    fn the_page_reader_is_asked(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        method: &str,
        body: Vec<u8>,
    ) -> (String, std::result::Result<Vec<u8>, String>) {
        use psibase_client_plugin::rt::testing as played;
        played::request(reads_a_page::dispatcher, "shop/view", number, method, body);
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let call = sent.remove(0);
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: call.to.clone(),
            method: call.method.clone(),
            body: call.body.clone(),
            on_behalf_of: None,
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
        let mut replies = plugin.replies(number);
        assert_eq!(replies.len(), 1, "the host answers a table call once");
        let (how, said) = replies.remove(0);
        played::reply(reads_a_page::dispatcher, call.request, &how, said);
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let answer = sent.remove(0);
        let result = if answer.method == OK {
            Ok(answer.body)
        } else {
            Err(psio::from_pssz::<String>(&answer.body).unwrap_or_default())
        };
        (call.method, result)
    }

    /// A PAGE OF A PLUGIN'S TABLE IS ANSWERED AS THE LIBRARY'S CONNECTION:
    /// the rows with their keys, whether rows lie after the page and before
    /// it, and the keys of its two ends. Three rows written by the plugin's
    /// own group of writes are read by twos: from the table's start, after
    /// the first page's end, and after the last key, where the page has no
    /// rows and so no ends. The binding's page call is named `table_scan`.
    /// THE FAULT: the host reads the page without its bound `after`, so
    /// every page is the first.
    #[tokio::test]
    async fn a_page_of_a_plugins_table_is_answered_with_its_rows_what_lies_beyond_it_and_its_two_ends(
    ) {
        use psibase_client_plugin::page::ScanConnection;
        use psibase_client_plugin::rt::testing as played;
        let (mut driver, plugin, _home) = a_driver("table-scan", false);
        played::reset();
        played::login(reads_a_page::dispatcher, "alice", "shop", "c0ffee");
        played::sent();
        let (put, written) =
            the_page_reader_is_asked(&mut driver, &plugin, 1, "put", psio::to_pssz(&()));
        let written = written.map(|said| psio::from_pssz::<bool>(&said).ok());
        // What a page says: its rows (key, value), whether rows lie after
        // it and before it, and its two ends.
        type Said = (
            Vec<(Vec<u8>, Vec<u8>)>,
            bool,
            bool,
            Option<Vec<u8>>,
            Option<Vec<u8>>,
        );
        let mut calls = vec![put];
        let mut pages: Vec<std::result::Result<Said, String>> = Vec::new();
        for (number, after) in [(2, None), (3, Some(vec![0u8])), (4, Some(vec![0xffu8, 0]))] {
            let (call, said) = the_page_reader_is_asked(
                &mut driver,
                &plugin,
                number,
                "page",
                psio::to_pssz(&(after,)),
            );
            calls.push(call);
            pages.push(said.and_then(|said| {
                let page = psio::from_pssz::<ScanConnection>(&said)
                    .map_err(|_| "the plugin answered bytes that are no page".to_string())?;
                Ok((
                    page.edges
                        .into_iter()
                        .map(|edge| (edge.cursor, edge.node))
                        .collect(),
                    page.page_info.has_next_page,
                    page.page_info.has_previous_page,
                    page.page_info.start_cursor,
                    page.page_info.end_cursor,
                ))
            }));
        }
        let expected: Vec<std::result::Result<Said, String>> = vec![
            Ok((
                vec![(vec![], vec![1]), (vec![0], vec![2])],
                true,
                false,
                Some(vec![]),
                Some(vec![0]),
            )),
            Ok((
                vec![(vec![0xff, 0], vec![3])],
                false,
                true,
                Some(vec![0xff, 0]),
                Some(vec![0xff, 0]),
            )),
            Ok((vec![], false, true, None, None)),
        ];
        assert_eq!(
            (calls, written, pages),
            (
                vec![
                    "table_apply".to_string(),
                    "table_scan".to_string(),
                    "table_scan".to_string(),
                    "table_scan".to_string()
                ],
                Ok(Some(true)),
                expected
            )
        );
    }

    // -----------------------------------------------------------------
    // A query of a plugin's own service that the node did not answer: what
    // the plugin is told (`query`, `read`, `read_at`; a subscription).

    /// Shop's plugin asks the host `method` with `arguments`, as its
    /// request `number`, and the driver runs until the plugin is answered.
    /// What the plugin was told where the answer is a failure: its text,
    /// whole. Anything else: how it was answered.
    async fn a_read_fails_as<T: psio::pssz::PsszPack<psio::Pssz>>(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        method: &str,
        arguments: &T,
    ) -> String {
        asks_host(driver, plugin, "shop", None, number, method, arguments);
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        match plugin.replies(number).pop() {
            Some((how, said)) if how == ERROR => psio::from_pssz::<String>(&said)
                .unwrap_or_else(|_| "a failure that is no text".to_string()),
            Some((how, _)) => format!("answered `{how}`"),
            None => "no answer".to_string(),
        }
    }

    /// A query in GraphQL text, as a plugin gives the host one.
    fn a_query() -> host::Query {
        host::Query {
            content_type: host::GRAPHQL.to_string(),
            body: b"{ thread(id: 7) { id } }".to_vec(),
        }
    }

    /// A SINGLE QUERY THE NODE REFUSED IS TOLD THE PLUGIN AS A
    /// SUBSCRIPTION'S REFUSAL IS, and as the browser's host tells both
    /// (Supervisor, refused-query.ts): a failure of the kind `refused`,
    /// "the node refused the query (<status>): <the answer's plain words>",
    /// the status as a number. By each of the three calls a plugin reads
    /// its own service with, and by a subscription of the same query.
    /// THE FAULT: the node client's own sentence handed to the plugin
    /// ("shop: query refused (500 Internal Server Error): ..."). It begins
    /// with the service's name, which is no kind, so the plugin takes the
    /// failure for its own module's (`plugin`) and cannot tell it from one.
    #[tokio::test]
    async fn a_single_query_the_node_refused_is_told_the_plugin_as_a_subscriptions_refusal_is() {
        // A service's abort, as a node answers it: status 500, the refusal as JSON ("no such thread: 7").
        let aborted = crate::refusal::answer(
            "service",
            "",
            "6e6f2073756368207468726561643a2037",
            "no such thread: 7",
        );
        let said = aborted.clone();
        let (mut driver, plugin, _home, _, _) = a_driver_on("query-refused", move |_, _| {
            (
                "500 Internal Server Error",
                String::new(),
                said.clone().into_bytes(),
            )
        })
        .await;
        let by_query = a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await;
        let by_read = a_read_fails_as(&mut driver, &plugin, 2, "read", &(a_query(),)).await;
        let by_read_at =
            a_read_fails_as(&mut driver, &plugin, 3, "read_at", &(a_query(), 0u32)).await;
        // The same query subscribed to, and the node's answer to it handed in as the event socket would.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            None,
            4,
            "subscribe",
            &(a_query(),),
        );
        driver.socket_event(events::Event::Answer {
            sub: driver.next_sub,
            block: 0,
            status: 500,
            body: aborted.into_bytes(),
            carried: None,
        });
        driver.settle();
        let by_subscription = plugin
            .replies(4)
            .pop()
            .map(|(_, said)| psio::from_pssz::<String>(&said).unwrap_or_default());
        // (A plugin reads the kind before the first ": ", `refused`, and the node's words after it.)
        let refused = "refused: the node refused the query (500): no such thread: 7".to_string();
        assert_eq!(
            (by_query, by_read, by_read_at, by_subscription),
            (
                refused.clone(),
                refused.clone(),
                refused.clone(),
                Some(refused)
            )
        );
    }

    /// A SINGLE QUERY ANSWERED WITH THE NODE'S SIGN THAT ITS TOKEN WAS
    /// PASSED OVER (gofractally/psibase#3440) is told the plugin as the
    /// browser's host tells it: `not-signed-in`, "the network no longer
    /// takes this sign-in", ON WHATEVER STATUS THE SIGN COMES: a 401, a
    /// 403, and the 200 of a node that serves everybody, whose body was
    /// made for nobody and is not handed on. WITHOUT THE SIGN A 401 AND A
    /// 403 ARE THE SERVICE'S OWN WORD: `refused`, with the status and the
    /// service's words, as every other status is told. A QUERY THAT
    /// CARRIED NO TOKEN can get no sign: its 401 is the sign-in's, as it
    /// always was, and its 403 is the answerer's word. THIS SESSION NAMES
    /// NO KEY, so there is nothing the sign-in could be renewed with
    /// ([`renewal`] has the sessions that have one): the kept sign-in is
    /// not dropped either, the node client holds the token it held, and
    /// the node was asked for no sign-in. THE FAULT: a status read as the
    /// sign-in's where a token went; the sign read on a refusal alone; a
    /// 401 to a query with no token told as the service's refusal, or a
    /// 403 to one as the sign-in's; the node client's own sentence handed
    /// to the plugin ("shop: query refused (401 Unauthorized): ..."),
    /// which a plugin takes for its own module's failure.
    #[tokio::test]
    async fn a_single_query_is_told_as_not_signed_in_by_the_sign_or_by_a_401_where_no_token_went() {
        const SIGN: &str = "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n";
        let mut found = Vec::new();
        for (name, token, status, head) in [
            ("query-401", true, "401 Unauthorized", ""),
            ("query-403", true, "403 Forbidden", ""),
            ("query-401-sign", true, "401 Unauthorized", SIGN),
            ("query-403-sign", true, "403 Forbidden", SIGN),
            ("query-200-sign", true, "200 OK", SIGN),
            ("query-401-no-token", false, "401 Unauthorized", ""),
            ("query-403-no-token", false, "403 Forbidden", ""),
        ] {
            let (mut driver, plugin, _home, lines, _) = a_driver_on(name, move |_, _| {
                (status, head.to_string(), b"sign-in required".to_vec())
            })
            .await;
            if !token {
                driver.node.token.set(None);
            }
            let told = [
                a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await,
                a_read_fails_as(&mut driver, &plugin, 2, "read", &(a_query(),)).await,
                a_read_fails_as(&mut driver, &plugin, 3, "read_at", &(a_query(), 0u32)).await,
            ];
            let sign_ins = lines
                .lock()
                .unwrap()
                .iter()
                .filter(|line| line.contains("/login"))
                .count();
            found.push((name, told, driver.node.token.get(), sign_ins));
        }
        // Each of the three reads told the same, the token the client
        // holds (`held`: the session's; otherwise none), and no sign-in.
        let thrice = |told: &str, held: bool| {
            (
                [(); 3].map(|_| told.to_string()),
                held.then(|| "alices-session".to_string()),
                0,
            )
        };
        let refused = |name, status: u16, held: bool| {
            let (told, token, sign_ins) = thrice(
                &format!("refused: the node refused the query ({status}): sign-in required"),
                held,
            );
            (name, told, token, sign_ins)
        };
        let not_signed_in = |name, held: bool| {
            let (told, token, sign_ins) = thrice(
                "not-signed-in: the network no longer takes this sign-in",
                held,
            );
            (name, told, token, sign_ins)
        };
        assert_eq!(
            found,
            [
                refused("query-401", 401, true),
                refused("query-403", 403, true),
                not_signed_in("query-401-sign", true),
                not_signed_in("query-403-sign", true),
                not_signed_in("query-200-sign", true),
                not_signed_in("query-401-no-token", false),
                refused("query-403-no-token", 403, false)
            ]
        );
    }

    // -----------------------------------------------------------------
    // A read of a plugin's own service THAT FAILED AS A REQUEST: the node
    // was not reached, the connection was lost while its answer came, or
    // the answer was a redirect (that one is with the renewals, where its
    // node is: `renewal`, a read sent on to a host outside). No answer of
    // the node was read. The plugin is told a failure of the kind `host`,
    // and after the kind the sentence the node's client says it in.

    /// What the node's client says of shop's query where it is asked as a
    /// plugin's read asks it and comes to nothing: the whole of its error
    /// (`{:#}`). Where the node answers: that it did.
    async fn as_the_client_says(driver: &Driver) -> String {
        let query = a_query();
        match driver
            .node
            .read("shop", &query.content_type, query.body)
            .await
        {
            Ok(_) => "the node answered".to_string(),
            Err(error) => format!("{error:#}"),
        }
    }

    /// THE NODE WAS NOT REACHED (nothing listens where this driver's node
    /// is): by each of the three calls a plugin reads its own service with
    /// it is told a failure OF THE KIND `host`, and after the kind the
    /// node client's own sentence, whole. THE FAULT: that sentence handed
    /// on alone. It names no kind, so the plugin takes the failure for its
    /// own module's (`plugin`) and cannot tell a network that is away from
    /// a sentence of its own.
    #[tokio::test]
    async fn a_read_of_a_node_that_was_not_reached_is_told_as_the_hosts_failure() {
        // How the client's sentence begins where no connection was made;
        // what follows it is the system's word for why.
        const NO_CONNECTION: &str =
            "error sending request for url (http://shop.psibase.localhost:1/pql-schema)";
        let (mut driver, plugin, _home) = a_driver("read-not-reached", false);
        let by_query = a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await;
        let by_read = a_read_fails_as(&mut driver, &plugin, 2, "read", &(a_query(),)).await;
        let by_read_at =
            a_read_fails_as(&mut driver, &plugin, 3, "read_at", &(a_query(), 0u32)).await;
        let sentence = as_the_client_says(&driver).await;
        let told = format!("host: {sentence}");
        assert_eq!(
            (
                by_query,
                by_read,
                by_read_at,
                sentence.starts_with(NO_CONNECTION)
            ),
            (told.clone(), told.clone(), told, true)
        );
    }

    /// THE CONNECTION WAS LOST WHILE THE ANSWER CAME: the node answers
    /// shop's query 200, says that its body comes in pieces and that the
    /// first has 64 bytes, sends seven of them and ends the connection.
    /// By each of the three calls the plugin is told a failure OF THE KIND
    /// `host`, and after the kind the node client's own sentence, whole.
    /// THE FAULT: that sentence handed on alone, which a plugin takes for
    /// its own module's failure.
    #[tokio::test]
    async fn a_read_whose_connection_was_lost_while_the_answer_came_is_told_as_the_hosts_failure() {
        const READ: &str = "POST /graphql HTTP/1.1";
        // How the client's sentence begins where an answer's body ended early.
        const ENDED_EARLY: &str = "error decoding response body";
        let (mut driver, plugin, _home, _, _) = a_driver_on("read-cut", |line, _| match line {
            READ => (
                "200 OK",
                "Transfer-Encoding: chunked\r\n".to_string(),
                b"40\r\n{\"data\"".to_vec(),
            ),
            // (Shop publishes no schema: its queries are posted as text.)
            _ => ("404 Not Found", String::new(), Vec::new()),
        })
        .await;
        let by_query = a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await;
        let by_read = a_read_fails_as(&mut driver, &plugin, 2, "read", &(a_query(),)).await;
        let by_read_at =
            a_read_fails_as(&mut driver, &plugin, 3, "read_at", &(a_query(), 0u32)).await;
        let sentence = as_the_client_says(&driver).await;
        let told = format!("host: {sentence}");
        assert_eq!(
            (
                by_query,
                by_read,
                by_read_at,
                sentence.starts_with(ENDED_EARLY)
            ),
            (told.clone(), told.clone(), told, true)
        );
    }

    /// THE ANSWER CAME WHOLE AND ITS BODY DOES NOT UNPACK: the node answers
    /// shop's query 200, says that its body is packed (`Content-Encoding:
    /// gzip`) and sends bytes that are no gzip stream, every one of them.
    /// The node's client comes to no answer. By each of the three calls
    /// the plugin is told a failure OF THE KIND `host`, and after the kind
    /// the client's own sentence, whole. THE FAULT: that sentence handed
    /// on alone, which a plugin takes for its own module's failure.
    #[tokio::test]
    async fn a_read_whose_answer_does_not_unpack_is_told_as_the_hosts_failure() {
        const READ: &str = "POST /graphql HTTP/1.1";
        let (mut driver, plugin, _home, _, _) =
            a_driver_on("read-not-gzip", |line, _| match line {
                READ => (
                    "200 OK",
                    "Content-Encoding: gzip\r\n".to_string(),
                    b"no gzip stream".to_vec(),
                ),
                // (Shop publishes no schema: its queries are posted as text.)
                _ => ("404 Not Found", String::new(), Vec::new()),
            })
            .await;
        let by_query = a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await;
        let by_read = a_read_fails_as(&mut driver, &plugin, 2, "read", &(a_query(),)).await;
        let by_read_at =
            a_read_fails_as(&mut driver, &plugin, 3, "read_at", &(a_query(), 0u32)).await;
        let sentence = as_the_client_says(&driver).await;
        let told = format!("host: {sentence}");
        assert_eq!(
            (by_query, by_read, by_read_at),
            (told.clone(), told.clone(), told)
        );
    }

    /// AN ANSWER OF THE NODE IS NO FAILURE OF THE REQUEST, WHATEVER ITS
    /// STATUS: shop's own 403 and the node's own 503 are told `refused`,
    /// with the status and the answer's words, as they were. THE FAULT:
    /// every read that came to nothing told as the host's failure: a
    /// plugin could no longer tell its service's refusal from a network
    /// that is away.
    #[tokio::test]
    async fn an_answer_of_the_node_keeps_its_kind_whatever_its_status() {
        let mut told = Vec::new();
        for (name, status, words) in [
            ("read-own-403", "403 Forbidden", "not yours"),
            (
                "read-503",
                "503 Service Unavailable",
                "the node is stopping",
            ),
        ] {
            let (mut driver, plugin, _home, _, _) = a_driver_on(name, move |_, _| {
                (status, String::new(), words.as_bytes().to_vec())
            })
            .await;
            told.push(a_read_fails_as(&mut driver, &plugin, 1, "query", &(a_query(),)).await);
        }
        assert_eq!(
            told,
            [
                "refused: the node refused the query (403): not yours",
                "refused: the node refused the query (503): the node is stopping"
            ]
        );
    }

    /// AND SO THE HOST'S OWN READ OF WHAT ACCOUNTS ARE CALLED
    /// (gofractally/psibase#3499): a plugin asks which account a typed
    /// name is, and nothing listens where the node is. It is told a
    /// failure OF THE KIND `host`, and after the kind the node client's own
    /// sentence, whole. THE FAULT: that sentence handed on alone, as this
    /// read's failures were.
    #[tokio::test]
    async fn a_names_read_of_a_node_that_was_not_reached_is_told_as_the_hosts_failure() {
        // How the client's sentence begins where no connection was made.
        const NO_CONNECTION: &str =
            "error sending request for url (http://accounts.psibase.localhost:1/graphql)";
        let (mut driver, plugin, _home) = a_driver("names-not-reached", false);
        let spelling = "a-very-long-account-name".to_string();
        let asked = names::names_query(&[names::typed_number(&spelling).unwrap()]);
        let told = a_read_fails_as(&mut driver, &plugin, 1, "account_of", &(spelling,)).await;
        let sentence = match driver.node.read_text_as_is(names::ACCOUNTS, &asked).await {
            Ok(_) => "the node answered".to_string(),
            Err(error) => format!("{error:#}"),
        };
        assert_eq!(
            (told, sentence.starts_with(NO_CONNECTION)),
            (format!("host: {sentence}"), true)
        );
    }

    /// AND SO A SUBSCRIPTION ASKED BEFORE THE SERVICE'S DOOR IS KNOWN: the
    /// host first asks shop how it takes a query, by a request of its own,
    /// and nothing listens where the node is. The plugin is told a failure
    /// OF THE KIND `host`, and after the kind the node client's own
    /// sentence, whole: a request of the host's failed, and the node said
    /// nothing of the query. THE FAULT: that sentence handed on alone, as
    /// the failures of this request were.
    #[tokio::test]
    async fn a_subscription_whose_door_was_not_reached_is_told_as_the_hosts_failure() {
        // How the client's sentence begins where no connection was made.
        const NO_CONNECTION: &str =
            "error sending request for url (http://shop.psibase.localhost:1/pql-schema)";
        let (mut driver, plugin, _home) = a_driver("door-not-reached", false);
        let told = a_read_fails_as(&mut driver, &plugin, 1, "subscribe", &(a_query(),)).await;
        let sentence = match driver.node.door("shop").await {
            Ok(_) => "the door was answered".to_string(),
            Err(error) => format!("{error:#}"),
        };
        assert_eq!(
            (told, sentence.starts_with(NO_CONNECTION)),
            (format!("host: {sentence}"), true)
        );
    }

    // -----------------------------------------------------------------
    // A plugin's sealed run ([`crate::sealed_modules`])

    mod asks_for_a_sealed_run {
        use psibase_client_plugin::host::SealedAnswer;
        use psibase_client_plugin::{interface, Incoming, LocalFuture, Result};

        interface! {
            pub trait Api = "notes" {
                /// `method` of notes' own sealed module `amounts`, run.
                fn own(method: String, records: Vec<Vec<u8>>, args: Vec<u8>) -> SealedAnswer;
                /// `method` of the sealed module `prove` of tools whose bytes have `hash`, run.
                fn shared(hash: String, method: String, records: Vec<Vec<u8>>, args: Vec<u8>) -> SealedAnswer;
            }
        }

        struct Notes;

        impl ApiHandler for Notes {
            async fn own(
                &self,
                method: String,
                records: Vec<Vec<u8>>,
                args: Vec<u8>,
            ) -> Result<SealedAnswer> {
                psibase_client_plugin::host::sealed_run("amounts", &method, records, args).await
            }
            async fn shared(
                &self,
                hash: String,
                method: String,
                records: Vec<Vec<u8>>,
                args: Vec<u8>,
            ) -> Result<SealedAnswer> {
                psibase_client_plugin::host::sealed_run_shared(
                    "tools", "prove", &hash, &method, records, args,
                )
                .await
            }
        }

        pub fn dispatcher(message: Incoming) -> LocalFuture<Result<Vec<u8>>> {
            Box::pin(async move { api_dispatch(&Notes, &message.method, &message.body).await })
        }
    }

    /// Notes' plugin, started in a runtime as new, is asked for `method`
    /// (`body`: its arguments) and asks its host AS THE RUNTIME'S BINDING
    /// ASKS: to whom, by which name and with which body is the binding's.
    /// The driver runs until the plugin is answered, and the answer is
    /// the binding's to read: what the plugin then answered its own
    /// asker, or the failure whole, its kind and its words.
    async fn a_sealed_run_asked(
        driver: &mut Driver,
        plugin: &Fake,
        number: u64,
        method: &str,
        body: Vec<u8>,
    ) -> std::result::Result<psibase_client_plugin::host::SealedAnswer, String> {
        use asks_for_a_sealed_run::dispatcher;
        use psibase_client_plugin::rt::testing as played;
        played::reset();
        played::login(dispatcher, "alice", "notes", "c0ffee");
        played::sent();
        played::request(dispatcher, "notes/view", 1, method, body);
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let call = sent.remove(0);
        // (The broker's plugin here is a stand-in that says what it is told to: it sends the binding's call
        // under its own instance and number, serving nobody's request.)
        plugin.will_say(Envelope {
            instance: plugin.instance(),
            request: number,
            to: call.to.clone(),
            method: call.method.clone(),
            body: call.body.clone(),
            on_behalf_of: None,
            ..Envelope::default()
        });
        driver.broker.notify("notes", "poke", vec![]);
        driver.settle();
        let end = Instant::now() + Duration::from_secs(60);
        while plugin.replies(number).is_empty() && Instant::now() < end {
            driver.step(Duration::from_millis(50)).await;
        }
        let (how, said) = plugin.replies(number).pop().expect("no answer");
        played::reply(dispatcher, call.request, &how, said);
        let mut sent = played::sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let answer = sent.remove(0);
        if answer.method == OK {
            psio::from_pssz(&answer.body)
                .map_err(|_| "the plugin answered no sealed answer".to_string())
        } else {
            Err(psio::from_pssz::<String>(&answer.body).unwrap_or_default())
        }
    }

    /// A PLUGIN'S SEALED RUN ON A TERMINAL, WHOLE: the runtime's binding
    /// asks (`sealed_run`, `sealed_run_shared`), the broker stamps whose
    /// plugin it is, the driver fetches the module from its app's site
    /// and asks the vault process, which runs it, and the binding reads
    /// the answer: sealed records and the module's result, or the failure
    /// with its kind and the words the browser's host has for it.
    /// FAULTS CAUGHT (each planted alone, seen to fail here, taken out):
    /// the driver without an answer to the two calls (the plugin is told
    /// there is no such method); the run made for another account than
    /// the one signed in.
    #[tokio::test]
    async fn a_plugins_sealed_run_is_answered_through_the_runtimes_binding_by_the_vault_process() {
        use crate::sealed_run::tests::{handed, hex, marked, named, texts};
        let dir = std::env::temp_dir().join(format!("psicl-driver-sealed-{}", std::process::id()));
        let (mut driver, plugin, home) = a_driver_at(dir, false, "alice", "notes");
        driver.vault = VaultClient::of_a_test(&Home(home.0.clone()));
        let key = crate::vaultd::tests::signing_key(7);
        driver
            .vault
            .take_in(
                "alice",
                &key,
                "a passphrase",
                &handed("alice", 0x2a, &[7; 32]),
            )
            .unwrap();
        let (amounts, _) = named(&marked(0));
        let (prove, hash) = named(&marked(5));
        for (site, module, bytes) in [("notes", "amounts", &amounts), ("tools", "prove", &prove)] {
            let at = home.0.join("sites").join(site);
            std::fs::create_dir_all(at.join("client/sealed")).unwrap();
            std::fs::write(at.join(format!("client/sealed/{module}.wasm")), bytes).unwrap();
            driver.apps.dev.insert(site.to_string(), at);
        }
        let own = |method: &str, records: &[Vec<u8>], args: &[u8]| {
            psio::to_pssz(&(method.to_string(), records.to_vec(), args.to_vec()))
        };
        let shared = |hash: String, method: &str, records: &[Vec<u8>], args: &[u8]| {
            psio::to_pssz(&(hash, method.to_string(), records.to_vec(), args.to_vec()))
        };

        let wrapped = a_sealed_run_asked(
            &mut driver,
            &plugin,
            1,
            "own",
            own("wrap", &[], b"amount 250"),
        )
        .await
        .unwrap();
        assert_eq!(
            (wrapped.declined, wrapped.result.len(), wrapped.sealed.len()),
            (0, 0, 1)
        );
        let revealed = a_sealed_run_asked(
            &mut driver,
            &plugin,
            2,
            "own",
            own("reveal", &wrapped.sealed, b""),
        )
        .await
        .unwrap();
        assert_eq!(texts(&revealed.result), ["amount 250"]);

        // Another package's module, named by the hash of its bytes: run for notes.
        let by_tools = a_sealed_run_asked(
            &mut driver,
            &plugin,
            3,
            "shared",
            shared(hex(&hash), "wrap", &[], b"by the shared module"),
        )
        .await
        .unwrap();
        let revealed = a_sealed_run_asked(
            &mut driver,
            &plugin,
            4,
            "shared",
            shared(hex(&hash), "reveal", &by_tools.sealed, b""),
        )
        .await
        .unwrap();
        assert_eq!(texts(&revealed.result), ["by the shared module"]);

        // What one module sealed the other does not open; and a file that is not the bytes of the hash named
        // is not run. Each is the plugin's failure, of the kind `host`, in the browser's host's words.
        let another_modules = a_sealed_run_asked(
            &mut driver,
            &plugin,
            5,
            "own",
            own("reveal", &by_tools.sealed, b""),
        )
        .await;
        assert_eq!(
            another_modules,
            Err("host: sealed_run: record 0 was not sealed by amounts for this app and account, or was changed".to_string())
        );
        let not_these_bytes = a_sealed_run_asked(
            &mut driver,
            &plugin,
            6,
            "shared",
            shared("00".repeat(32), "wrap", &[], b"x"),
        )
        .await;
        assert_eq!(
            not_these_bytes,
            Err(format!("host: sealed_run: tools's sealed module prove is not the build that is named: its site has {}, and {} is named", hex(&hash), "00".repeat(32)))
        );
    }

    // -----------------------------------------------------------------
    // A subscription that came to nothing: the app's next one is held for
    // a person's moment in that app, and no timer passes a held one on.
    // THE BROWSER HOST'S RULE (host.ts; stated there by
    // host-let-go.test.ts, host-replaced.test.ts and
    // host-held-said.test.ts; where the two hosts differ is said at the
    // rule, above [`Driver::kept_long`]), on the driver's
    // clock, which a test moves. A wait is looked at half way through it
    // and at its end. NO TEST HERE WAITS: most run with no runtime at all,
    // where a timer could not even be set.

    pub(crate) const MARKET: &str = "market";
    pub(crate) const LIST: &str = "{ markets }";
    const WIDER: &str = "{ markets mine: orders }";
    const A_DAY: u64 = 24 * 60 * 60_000;
    const GUESTS_WORDS: &str =
        "not-signed-in: sign in to follow this live: the network tells a guest of blocks only";
    const NOTHING: [&str; 0] = [];

    /// A driver with the plugin of `market` (of the contract that carries
    /// streams: a subscription is answered more than once) and that app's
    /// view on one terminal; and THE EVENT SOCKET, PLAYED: what the driver
    /// sends it is kept, and the test says what the node answers. Nothing
    /// reaches a node.
    pub(crate) struct Live {
        pub(crate) driver: Driver,
        pub(crate) plugin: Fake,
        /// The terminal that has the market's view.
        seat: SeatId,
        socket: mpsc::UnboundedReceiver<events::Command>,
        /// The queries the socket was asked, by the subscription's number.
        queries: HashMap<u32, Vec<u8>>,
        /// The plugin's last request.
        number: u64,
        _home: OwnHome,
    }

    impl Live {
        /// For alice, in a broker process: the views run outside the
        /// broker, and the market's is on the terminal 1.
        pub(crate) fn made(name: &str) -> Live {
            Live::of(name, "alice", true)
        }

        /// For `user` ("": nobody is signed in). `outside` false: a psicl
        /// with a broker of its own, whose one terminal is 0.
        pub(crate) fn of(name: &str, user: &str, outside: bool) -> Live {
            let (mut driver, _shop, home) = a_driver_of(name, outside, user, "shop");
            let (commands, socket) = mpsc::unbounded_channel();
            driver.socket = Some(commands);
            let seat = match outside {
                true => {
                    driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
                    1
                }
                false => 0,
            };
            let plugin = Fake::streams();
            driver.broker.add_plugin(MARKET, Box::new(plugin.clone()));
            driver.open_view(seat, MARKET, Box::new(Fake::streams()));
            driver.settle();
            Live {
                driver,
                plugin,
                seat,
                socket,
                queries: HashMap::new(),
                number: 100,
                _home: home,
            }
        }

        /// The node knows this client as a guest: it gave it a token, and
        /// nobody is signed in ([`Live::of`] with no user).
        pub(crate) fn known_as_a_guest(&mut self) {
            self.driver
                .node
                .token
                .set(Some("a guest's token".to_string()));
        }

        /// The plugin's request to subscribe to `query`, as its `number`.
        fn request(&self, number: u64, query: host::Query) -> Envelope {
            Envelope {
                instance: self.plugin.instance(),
                request: number,
                to: HOST.to_string(),
                method: "subscribe".to_string(),
                body: psio::to_pssz(&(query,)),
                ..Envelope::default()
            }
        }

        /// The plugin hears something and makes what requests it was told to.
        fn turn(&mut self) {
            self.driver.broker.notify(MARKET, "poke", vec![]);
            self.driver.settle();
        }

        /// The plugin subscribes to `query`, OF ITS OWN ACCORD (it serves no
        /// request of a view): the number of its request.
        fn subscribes_to(&mut self, query: host::Query) -> u64 {
            self.number += 1;
            self.plugin.will_say(self.request(self.number, query));
            self.turn();
            self.number
        }

        /// The same for a pql request of the bytes of `query`.
        pub(crate) fn subscribes(&mut self, query: &str) -> u64 {
            self.subscribes_to(host::Query::pql(query.as_bytes().to_vec()))
        }

        /// A PLUGIN THAT KEEPS ITS SUBSCRIPTION UP asks again the moment
        /// one ends: it will subscribe to `query` with the next thing it
        /// hears. The number of that request.
        pub(crate) fn will_subscribe(&mut self, query: &str) -> u64 {
            self.number += 1;
            let query = host::Query::pql(query.as_bytes().to_vec());
            self.plugin.will_say(self.request(self.number, query));
            self.number
        }

        /// The plugin will let go of its request `number` with the next
        /// thing it hears.
        fn will_let_go(&self, number: u64) {
            self.plugin.will_say(Envelope {
                instance: self.plugin.instance(),
                to: HOST.to_string(),
                method: psibase_client_plugin::envelope::CANCEL.to_string(),
                body: psio::to_pssz(&number),
                ..Envelope::default()
            });
        }

        /// The plugin lets go of its request `number`.
        fn lets_go(&mut self, number: u64) {
            self.will_let_go(number);
            self.turn();
        }

        /// The node answers the subscription `sub` (200) with `body`.
        fn answers_with(&mut self, sub: u32, body: Vec<u8>) {
            self.driver.socket_event(events::Event::Answer {
                sub,
                block: 10,
                status: 200,
                body,
                carried: None,
            });
            self.driver.settle();
        }

        pub(crate) fn answers(&mut self, sub: u32) {
            self.answers_with(sub, b"{}".to_vec());
        }

        /// The node refuses the subscription `sub` (403).
        pub(crate) fn refuses(&mut self, sub: u32) {
            self.driver.socket_event(events::Event::Answer {
                sub,
                block: 10,
                status: 403,
                body: b"permission denied".to_vec(),
                carried: None,
            });
            self.driver.settle();
        }

        /// What the socket was sent since the test last looked: `ask N
        /// <query>` for the subscription N, `stop N` for one that is
        /// ended, `connect` for the driver's word to a socket that waits.
        pub(crate) fn sent(&mut self) -> Vec<String> {
            let mut said = Vec::new();
            while let Ok(command) = self.socket.try_recv() {
                said.push(match command {
                    events::Command::Subscribe { sub, query, .. } => {
                        let text = String::from_utf8_lossy(&query).into_owned();
                        self.queries.insert(sub, query);
                        format!("ask {sub} {text}")
                    }
                    events::Command::Unsubscribe { sub } => format!("stop {sub}"),
                    events::Command::Connect => "connect".to_string(),
                });
            }
            said
        }

        /// How often the plugin's request `number` was answered `method`.
        fn heard(&self, number: u64, method: &str) -> usize {
            let replies = self.plugin.replies(number);
            replies.iter().filter(|(said, _)| said == method).count()
        }

        /// The driver's clock moves on by `ms`.
        pub(crate) fn pass(&mut self, ms: u64) {
            self.driver.ahead_ms += ms;
        }

        /// The event socket's word is "live".
        pub(crate) fn live(&mut self) {
            self.driver.connection = Connection::Live;
        }

        /// What a terminal's bar says of the connection while the market's
        /// view is in front there.
        fn said(&self) -> Connection {
            self.driver.said_to(MARKET)
        }

        /// A message of the terminal's to the market's view there.
        fn tells(&mut self, method: &str) {
            self.driver.tell_view(self.seat, MARKET, method, Vec::new());
            self.driver.settle();
        }

        /// THE PERSON PRESSES A KEY in the market's view.
        fn key(&mut self) {
            self.tells("key");
        }

        /// The node refused the plugin's subscription to the list, and the
        /// plugin, which keeps it up, asked again at once: the number of
        /// that request. What the socket was sent is looked at.
        pub(crate) fn refused(&mut self) -> u64 {
            self.subscribes(LIST);
            let next = self.will_subscribe(LIST);
            self.refuses(1);
            assert_eq!(self.sent(), ["ask 1 { markets }", "stop 1"]);
            next
        }

        /// The event socket says `event` to the driver.
        pub(crate) fn socket_says(&mut self, event: events::Event) {
            self.driver.socket_event(event);
            self.driver.settle();
        }

        /// How many subscriptions are held, their plugins waiting or not.
        pub(crate) fn held(&self) -> usize {
            self.driver.held.len()
        }
    }

    /// FOR A CASE THAT SEES WHAT A LOOP WAITS FOR: this driver looks at
    /// its modules on no clock the case lives to see (a day from now).
    /// The module check ends a step's wait when its time comes
    /// ([`Driver::step`]), and its time is the environment's to set
    /// (`PSICL_MODULE_CHECK_MS`). With it out of the way, a wait that the
    /// case's fault leaves is ended by nothing else.
    pub(crate) fn checks_its_modules_on_no_clock(driver: &mut Driver) {
        driver.module_check = Duration::from_secs(24 * 60 * 60);
        driver.last_module_check = Instant::now();
    }

    /// A PLUGIN PLAYED BY A FUNCTION: each thing the plugin is delivered
    /// is handed to the function with the plugin's instance, and what the
    /// function gives is what the plugin sends, IN THE SAME TURN. (A
    /// [`Fake`] sends what it was told to with its next delivery, whatever
    /// that is: it cannot answer a request whose number it learns only
    /// with the delivery.) It declares the contract that carries streams.
    pub(crate) struct Acting<F>(u64, F);

    impl<F: FnMut(u64, &Envelope) -> Vec<Envelope>> Acting<F> {
        pub(crate) fn of(does: F) -> Acting<F> {
            Acting(0, does)
        }
    }

    impl<F: FnMut(u64, &Envelope) -> Vec<Envelope>> psibase_broker::ModuleIo for Acting<F> {
        fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>> {
            if envelope.method == psibase_client_plugin::envelope::LOGIN {
                self.0 = envelope.instance;
            }
            Ok((self.1)(self.0, envelope))
        }
        fn contract(&self) -> u32 {
            psibase_client_plugin::CONTRACT_STREAMS
        }
    }

    /// What a played plugin of `instance` sends: its request `number` to
    /// the host (`method`, with `body`), made while it serves `serving`.
    pub(crate) fn to_the_host(
        instance: u64,
        serving: Option<u64>,
        number: u64,
        method: &str,
        body: Vec<u8>,
    ) -> Envelope {
        Envelope {
            instance,
            request: number,
            to: HOST.to_string(),
            method: method.to_string(),
            body,
            on_behalf_of: serving,
            ..Envelope::default()
        }
    }

    /// The same: its subscription to the pql request `query`.
    pub(crate) fn a_subscription_to(instance: u64, number: u64, query: &str) -> Envelope {
        let query = psio::to_pssz(&(host::Query::pql(query.as_bytes().to_vec()),));
        to_the_host(instance, None, number, "subscribe", query)
    }

    /// The same: its subscription to `query` in GraphQL text. (How its
    /// service takes a query is asked of the node first, where the session
    /// does not know it.)
    pub(crate) fn a_text_subscription_to(instance: u64, number: u64, query: &str) -> Envelope {
        let query = host::Query {
            content_type: host::GRAPHQL.to_string(),
            body: query.as_bytes().to_vec(),
        };
        let query = psio::to_pssz(&(query,));
        to_the_host(instance, None, number, "subscribe", query)
    }

    /// And its answer to the request `request` it was delivered: nothing,
    /// as the probe's `other` answers (`crate::reflect::tests`).
    pub(crate) fn its_answer_to(instance: u64, request: u64) -> Envelope {
        Envelope {
            instance,
            in_reply_to: Some(request),
            method: OK.to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        }
    }

    /// WHAT THE EVENT SOCKET WILL SAY TO A DRIVER THAT SOMEBODY ELSE STEPS
    /// (a command's call, which has the driver while it runs): each thing
    /// said here comes with a step of the driver's, in order. Nothing
    /// waits: what is said before the call is polled is there for it.
    #[derive(Clone)]
    pub(crate) struct Wire(mpsc::UnboundedSender<Msg>);

    impl Wire {
        pub(crate) fn says(&self, event: events::Event) {
            let _ = self.0.send(Msg::Socket(event));
        }

        fn answer(&self, sub: u32, status: u16, body: &[u8]) {
            self.says(events::Event::Answer {
                sub,
                block: 10,
                status,
                body: body.to_vec(),
                carried: None,
            })
        }

        /// The node answers the subscription `sub` (200).
        pub(crate) fn answers(&self, sub: u32) {
            self.answer(sub, 200, b"{}")
        }

        /// The node refuses the subscription `sub` (403).
        pub(crate) fn refuses(&self, sub: u32) {
            self.answer(sub, 403, b"permission denied")
        }
    }

    impl Live {
        pub(crate) fn wire(&self) -> Wire {
            Wire(self.driver.tx.clone())
        }
    }

    /// AFTER A SUBSCRIPTION THE NODE REFUSED, THE APP'S NEXT ONE IS HELD,
    /// AND ASKED FOR ONCE AT A MOMENT OF THAT APP AFTER THE WAIT. Its call
    /// stays open and unanswered meanwhile. A moment inside the wait asks
    /// nothing, the clock alone asks nothing however far it is moved, and
    /// neither does a moment of another app that has a view of its own.
    #[test]
    fn after_a_subscription_the_node_refused_the_apps_next_one_is_held_and_asked_for_once_at_a_moment_of_that_app_after_the_wait(
    ) {
        let mut m = Live::made("held-refused");
        // (Another app with a view of its own on the same terminal.)
        m.driver.open_view(1, "shop", Box::new(Fake::streams()));
        m.driver.settle();
        m.subscribes(LIST);
        assert_eq!(m.sent(), ["ask 1 { markets }"]);
        // The plugin keeps its subscription up: it asks again the moment one ends.
        let next = m.will_subscribe(LIST);
        m.refuses(1);
        // It is ended at the node, and THE NEXT ONE IS NOT ASKED FOR: its call stays open, unanswered.
        assert_eq!(m.sent(), ["stop 1"]);
        assert!(m.plugin.replies(next).is_empty());
        // A MOMENT INSIDE THE WAIT (2 s from the refusal) asks nothing.
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        // HOWEVER FAR THE CLOCK IS MOVED nothing is asked: the wait's end is no event.
        m.pass(A_DAY);
        m.driver.tick();
        m.driver.settle();
        assert_eq!(m.sent(), NOTHING);
        // ANOTHER APP'S MOMENT asks nothing for an app that has a view of its own.
        m.driver.tell_view(1, "shop", "key", Vec::new());
        m.driver.settle();
        assert_eq!(m.sent(), NOTHING);
        // A moment of the market's: it is asked for, ONCE.
        m.key();
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
        m.key();
        assert_eq!(m.sent(), NOTHING);
    }

    /// NOTHING IS SCHEDULED FOR A HELD SUBSCRIPTION. The hold is made under
    /// a runtime that is entered and never run, where a timer is a task
    /// that stays: the runtime has as many tasks after the hold as before
    /// it. The next moment after the wait asks.
    #[test]
    fn nothing_is_scheduled_for_a_held_subscription() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let mut m = Live::made("held-no-timer");
        m.subscribes(LIST);
        let next = m.will_subscribe(LIST);
        let before = runtime.metrics().num_alive_tasks();
        m.refuses(1);
        assert!(m.plugin.replies(next).is_empty());
        assert_eq!(runtime.metrics().num_alive_tasks(), before);
        m.pass(2000);
        m.key();
        assert_eq!(
            m.sent(),
            ["ask 1 { markets }", "stop 1", "ask 2 { markets }"]
        );
    }

    #[test]
    fn a_press_of_the_pointer_in_the_apps_view_and_the_view_coming_to_the_front_are_moments_and_what_the_terminal_says_of_itself_is_none(
    ) {
        // A press of the pointer that the terminal passes to the view.
        let mut m = Live::made("moment-mouse");
        m.refused();
        m.pass(2000);
        m.tells("mouse");
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
        // The view is opened or comes to the front on its terminal.
        let mut m = Live::made("moment-front");
        m.refused();
        m.pass(1000);
        m.driver.view_front(1, MARKET);
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        // (A terminal that does not have the app's view is nobody's moment.)
        m.driver
            .attach(2, None, None, crate::keep::Kept::Nothing, 0);
        m.driver.view_front(2, MARKET);
        m.driver.tell_view(2, MARKET, "key", Vec::new());
        m.driver.settle();
        assert_eq!(m.sent(), NOTHING);
        m.driver.view_front(1, MARKET);
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
        // NO MOMENT: the size of the terminal, a tick the view asked for, and what the plugin asks
        // the host of its own accord.
        let runtime = never_run();
        let _entered = runtime.enter();
        let mut m = Live::made("moment-none");
        m.refused();
        m.pass(2000);
        m.tells("resize");
        m.tells(term::TICK);
        assert_eq!(m.sent(), NOTHING);
        let at = m.driver.now() / 1000 + 100;
        wakes_at(&mut m.driver, &m.plugin, MARKET, 90, at);
        assert_eq!(m.sent(), NOTHING);
        m.key();
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
    }

    #[test]
    fn a_key_to_a_view_that_is_the_brokers_member_is_a_moment_too() {
        // A psicl with a broker of its own: its one terminal is 0, and the view is a member of the broker.
        let mut m = Live::of("moment-member", "alice", false);
        m.refused();
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
    }

    #[test]
    fn a_different_query_after_one_that_was_answered_and_let_go_of_at_once_is_asked_for_at_once_and_the_same_query_again_is_held(
    ) {
        let mut m = Live::made("replaced");
        let list = m.subscribes(LIST);
        m.answers(1);
        assert_eq!(m.heard(list, NEXT), 1);
        // 100 ms after its answer the plugin replaces it by a wider one: asked for AT ONCE, with no moment.
        m.pass(100);
        m.lets_go(list);
        let wider = m.subscribes(WIDER);
        assert_eq!(
            m.sent(),
            [
                "ask 1 { markets }",
                "stop 1",
                "ask 2 { markets mine: orders }"
            ]
        );
        // THE SAME QUERY AGAIN IS HELD: the one just let go of, and one let go of earlier in the row.
        m.answers(2);
        m.lets_go(wider);
        let again = m.subscribes(WIDER);
        m.subscribes(LIST);
        assert_eq!(m.sent(), ["stop 2"]);
        assert!(m.plugin.replies(again).is_empty());
        // A REPLACEMENT DOES NOT LENGTHEN THE WAIT: it is 2 s from the last one let go of, not 4 s. A
        // moment inside it asks nothing; one after it has both asked for.
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        assert_eq!(
            m.sent(),
            ["ask 3 { markets mine: orders }", "ask 4 { markets }"]
        );
    }

    #[test]
    fn while_a_refusal_waits_for_its_moment_a_subscription_let_go_of_changes_nothing_of_it_and_lengthens_the_wait(
    ) {
        let mut m = Live::made("refused-then-let-go");
        // The list is answered and stands; the wider one is refused: every query of the app's is held.
        let list = m.subscribes(LIST);
        m.answers(1);
        m.subscribes(WIDER);
        m.refuses(2);
        // The plugin lets go of the list, answered a moment ago. A DIFFERENT query is still held.
        m.lets_go(list);
        m.subscribes("{ other }");
        assert_eq!(
            m.sent(),
            [
                "ask 1 { markets }",
                "ask 2 { markets mine: orders }",
                "stop 2",
                "stop 1"
            ]
        );
        // It came to nothing after a failure that held them all: the wait is the next longer one (4 s).
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), ["ask 3 { other }"]);
    }

    /// ONE TURN of a plugin that changes its query in every turn: it
    /// subscribes to a query of its own for turn `n`, and where that is
    /// asked for at once the node answers and the plugin lets go of it at
    /// once. What the socket was sent in the turn.
    fn a_turn(m: &mut Live, n: u32) -> Vec<String> {
        let asked = m.subscribes(&format!("{{ turn{n} }}"));
        let mut sent = m.sent();
        if let Some(sub) = sent.first().and_then(|said| said.split(' ').nth(1)) {
            m.answers(sub.parse().unwrap());
            m.lets_go(asked);
            sent.extend(m.sent());
        }
        sent
    }

    #[test]
    fn the_eighth_short_lived_subscription_in_a_row_holds_the_apps_next_whatever_it_asks_and_the_seventh_does_not(
    ) {
        let mut m = Live::made("short-row");
        for n in 1..=7 {
            assert_eq!(
                a_turn(&mut m, n),
                [format!("ask {n} {{ turn{n} }}"), format!("stop {n}")]
            );
        }
        // After the seventh a query not asked before is still asked for at once: the eighth.
        assert_eq!(a_turn(&mut m, 8), ["ask 8 { turn8 }", "stop 8"]);
        // After the eighth the next is held, though it was never asked before.
        assert_eq!(a_turn(&mut m, 9), NOTHING);
        // The first hold at the bound waits 2 s, whatever was replaced meanwhile.
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), ["ask 9 { turn9 }"]);

        // A REFUSAL IN THE ROW DOES NOT END IT: seven short-lived ones, one the node refuses, and the
        // next short-lived one is the eighth.
        let mut m = Live::made("short-row-refused");
        for n in 1..=7 {
            a_turn(&mut m, n);
        }
        m.subscribes("{ refused }");
        let next = m.will_subscribe("{ eighth }");
        m.refuses(8);
        m.pass(4000);
        m.key();
        m.answers(9);
        m.lets_go(next);
        m.subscribes("{ after }");
        assert_eq!(
            m.sent(),
            ["ask 8 { refused }", "stop 8", "ask 9 { eighth }", "stop 9"]
        );
    }

    #[test]
    fn a_subscription_that_was_kept_for_a_second_ends_the_row_and_the_count() {
        // Let go of after a second: the row of short-lived ones is over.
        let mut m = Live::made("kept-row");
        for n in 1..=7 {
            assert_eq!(a_turn(&mut m, n).len(), 2);
        }
        let kept = m.subscribes("{ kept }");
        // (Answered AFTER the last one came to nothing: later by the clock.)
        m.pass(1);
        m.answers(8);
        m.pass(1000);
        m.lets_go(kept);
        assert_eq!(m.sent(), ["ask 8 { kept }", "stop 8"]);
        // (Had the row not ended, the first of these was its eighth, and the second was held.)
        for n in 9..=15 {
            assert_eq!(
                a_turn(&mut m, n),
                [format!("ask {n} {{ turn{n} }}"), format!("stop {n}")]
            );
        }

        // Kept while the chain's head moves on: the count is over, and a NEW failure waits 2 s
        // again, not 4 s.
        let mut m = Live::made("kept-count");
        m.refused();
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
        m.answers(2);
        m.pass(1000);
        m.driver
            .socket_event(events::Event::Head(Head { block: 11, time: 0 }));
        m.driver.settle();
        m.subscribes(WIDER);
        m.will_subscribe(WIDER);
        m.refuses(3);
        m.sent();
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), ["ask 4 { markets mine: orders }"]);
    }

    /// The node tells of a new head of the chain: `block`.
    fn the_head_moves(m: &mut Live, block: u32) {
        m.driver
            .socket_event(events::Event::Head(Head { block, time: 0 }));
        m.driver.settle();
    }

    /// The market's record of what came to nothing: its count, and how
    /// many of its row were short-lived. None: it has none.
    fn record(m: &Live) -> Option<(u32, u32)> {
        m.driver
            .failed_subs
            .get(MARKET)
            .map(|failed| (failed.count, failed.short))
    }

    /// What the socket was sent, as [`Live::sent`] tells it.
    fn sent_as(said: &[&str]) -> Vec<String> {
        said.iter().map(|said| said.to_string()).collect()
    }

    /// THE LIST IS ANSWERED AND STANDS for five seconds; then the wider
    /// query is asked for, as the subscription 2 (the test says what the
    /// node makes of it). The driver, and the number of the plugin's
    /// request for the list.
    ///
    /// (ON THE PLAYED SOCKET two subscriptions of one app stand side by
    /// side. The program's socket keeps one for a service and ends the
    /// older when a newer is sent (`events.rs`): there, what comes to
    /// nothing beside one that stands is one that was never sent, as a
    /// subscription whose door's request failed. The driver's rule is one
    /// for both, and it is what these tests hold.)
    fn the_list_stands_and_the_wider_is_asked_for(name: &str) -> (Live, u64) {
        let mut m = Live::made(name);
        let list = m.subscribes(LIST);
        m.answers(1);
        m.pass(5000);
        m.subscribes(WIDER);
        (m, list)
    }

    /// THE WAIT IS A FLOOR: A SUBSCRIPTION THAT STOOD BEFORE THE FAILURE
    /// DOES NOT END THE RECORD WHEN THE HEAD MOVES. The list stands; the
    /// wider query is refused, and the plugin, which keeps it up, asks
    /// again at once: held. THE CHAIN'S HEAD MOVES: the record is still
    /// there and the call still held, unanswered. A moment inside the wait
    /// passes nothing on; a moment after it passes the call on. Refused
    /// again: the count is 2, and the wait is the doubled one, whether the
    /// head moves or not. THE FAULT: the look at a head that takes ANY
    /// kept subscription of the app's: the record is gone at the head,
    /// the moment inside the wait has the node asked, and the next
    /// refusal counts from one again.
    #[test]
    fn a_subscription_that_stood_before_a_failure_does_not_end_the_record_when_the_head_moves() {
        let (mut m, _) = the_list_stands_and_the_wider_is_asked_for("floor-head");
        let next = m.will_subscribe(WIDER);
        m.refuses(2);
        m.sent();
        the_head_moves(&mut m, 11);
        let at_the_head = (
            record(&m),
            m.driver.held.len(),
            m.plugin.replies(next).len(),
        );
        m.pass(1000);
        m.key();
        let inside = m.sent();
        m.pass(1000);
        m.key();
        let after = m.sent();
        m.will_subscribe(WIDER);
        m.refuses(3);
        m.sent();
        let again = record(&m);
        the_head_moves(&mut m, 12);
        m.pass(2000);
        m.key();
        let inside_the_doubled = m.sent();
        m.pass(2000);
        m.key();
        assert_eq!(
            (
                at_the_head,
                inside,
                after,
                again,
                inside_the_doubled,
                m.sent()
            ),
            (
                (Some((1, 0)), 1, 0),
                sent_as(&[]),
                sent_as(&["ask 3 { markets mine: orders }"]),
                Some((2, 0)),
                sent_as(&[]),
                sent_as(&["ask 4 { markets mine: orders }"])
            )
        );
    }

    /// AN ANSWER THAT COMES AGAIN IS NO FIRST ANSWER. The list stands; the
    /// wider query is refused, and the plugin asks nothing more. Then the
    /// list is answered AGAIN (the driver takes an answer for a number
    /// whenever one comes), a second passes and the head moves: the
    /// record is still there. THE FAULT: the look by the time of a
    /// subscription's LAST answer: that answer came after the failure,
    /// and the record is gone.
    #[test]
    fn an_answer_that_comes_again_for_a_subscription_that_stood_before_the_failure_ends_nothing() {
        let (mut m, _) = the_list_stands_and_the_wider_is_asked_for("floor-again");
        m.refuses(2);
        m.pass(1);
        m.answers(1);
        m.pass(1000);
        the_head_moves(&mut m, 11);
        assert_eq!(record(&m), Some((1, 0)));
    }

    /// A PLUGIN THAT PAUSES BY ITSELF IS HELD ALL THE SAME, where no
    /// subscription of its app's was answered after the failure and kept
    /// meanwhile. The list stands; the wider query is refused, and the
    /// plugin does not ask again at once. The chain's head moves. Later
    /// than the wait, with no moment of the person's, the plugin
    /// subscribes anew: HELD, and nothing is asked of the node (the list
    /// stood before the failure). THE FAULTS: the look at a head that
    /// takes any kept subscription; and the look that does not compare
    /// the first answer with the failure: the record is gone at the head,
    /// and the new one is asked for at once.
    #[test]
    fn after_the_head_moved_what_a_plugin_asks_anew_of_its_own_accord_is_still_held() {
        let (mut m, _) = the_list_stands_and_the_wider_is_asked_for("floor-pause");
        m.refuses(2);
        m.sent();
        the_head_moves(&mut m, 11);
        m.pass(3000);
        let anew = m.subscribes(WIDER);
        assert_eq!(
            (m.sent(), m.driver.held.len(), m.plugin.replies(anew).len()),
            (sent_as(&[]), 1, 0)
        );
    }

    /// WHAT DOES END THE RECORD: a subscription of the app's that was
    /// answered AFTER the failure and kept for a second. The list is
    /// refused, the plugin's next one is held, and a moment after the wait
    /// passes it on: answered. A head that comes before it was kept for a
    /// second ends nothing; a head a second after its answer ends the
    /// record, count and row. AND SO DOES ITS PLUGIN'S LETTING GO OF IT
    /// THEN. THE FAULTS: a head that ends no record; and a let-go that
    /// ends none.
    #[test]
    fn a_subscription_answered_after_the_failure_and_kept_for_a_second_ends_the_record() {
        // When the head moves.
        let mut m = Live::made("floor-ends-head");
        m.refused();
        m.pass(2000);
        m.key();
        m.answers(2);
        the_head_moves(&mut m, 11);
        let too_early = record(&m);
        m.pass(1000);
        the_head_moves(&mut m, 12);
        // When its plugin lets go of it.
        let mut n = Live::made("floor-ends-let-go");
        let next = n.refused();
        n.pass(2000);
        n.key();
        n.answers(2);
        n.pass(1000);
        let before = record(&n);
        n.lets_go(next);
        assert_eq!(
            (too_early, record(&m), before, record(&n)),
            (Some((1, 0)), None, Some((1, 0)), None)
        );
    }

    /// "AFTER" IS STRICTLY LATER BY THE CLOCK: a subscription first
    /// answered AT THE VERY TIME of the failure does not end the record.
    /// The list is refused, a moment after the wait passes the plugin's
    /// next one on, and it is answered. (The driver's clock is the
    /// machine's, which a test moves on and cannot hold: the test writes
    /// that answer's time as the failure's own.) It stands for a second
    /// and the head moves: the record is still there. THE FAULT: "not
    /// earlier" in place of "later".
    #[test]
    fn a_subscription_first_answered_at_the_very_time_of_the_failure_does_not_end_the_record() {
        let mut m = Live::made("floor-tie");
        m.refused();
        m.pass(2000);
        m.key();
        m.answers(2);
        let first = m.driver.subs.get(&2).and_then(|sub| sub.at);
        if let (Some(failed), Some(first)) = (m.driver.failed_subs.get_mut(MARKET), first) {
            failed.at = first;
        }
        m.pass(1000);
        the_head_moves(&mut m, 11);
        assert_eq!((first.is_some(), record(&m)), (true, Some((1, 0))));
    }

    /// THE RECORD STAYS WHILE A CALL OF THE APP'S IS HELD THAT SOMEBODY
    /// WAITS FOR. The list is answered and let go of at once; asked again,
    /// it is held. The wider query is asked for at once, answered after
    /// that, and stands for a second: the head moves, AND THE RECORD
    /// STAYS, for the held call was not asked for yet. A moment after the
    /// wait passes the held call on: at the next head the record is over.
    /// AND A HELD CALL WHOSE ASKER ENDED KEEPS NOTHING: the plugin is
    /// started again while its call is held; the wider query of the new
    /// instance is answered and stands for a second, and a head ends the
    /// record, with the dead call still on the list. THE FAULTS: the held
    /// call not looked at; and a held call counted though nobody waits
    /// for it.
    #[test]
    fn the_record_stays_while_a_call_of_the_apps_is_held_that_somebody_waits_for() {
        let mut m = Live::made("floor-held");
        let list = m.subscribes(LIST);
        m.answers(1);
        m.lets_go(list);
        m.subscribes(LIST);
        m.pass(1);
        m.subscribes(WIDER);
        m.answers(2);
        m.pass(1000);
        the_head_moves(&mut m, 11);
        let while_held = (record(&m), m.driver.held.len());
        m.sent();
        m.pass(1000);
        m.key();
        let passed_on = m.sent();
        the_head_moves(&mut m, 12);
        let after = record(&m);
        // The asker of the held call ended: the plugin was started again.
        let mut n = Live::made("floor-held-ended");
        let list = n.subscribes(LIST);
        n.answers(1);
        n.lets_go(list);
        n.subscribes(LIST);
        let started_again = Fake::streams();
        n.driver
            .broker
            .add_plugin(MARKET, Box::new(started_again.clone()));
        n.driver.settle();
        n.plugin = started_again;
        n.pass(1);
        n.subscribes(WIDER);
        n.answers(2);
        n.pass(1000);
        the_head_moves(&mut n, 11);
        assert_eq!(
            (
                while_held,
                passed_on,
                after,
                (record(&n), n.driver.held.len())
            ),
            (
                (Some((1, 1)), 1),
                sent_as(&["ask 3 { markets }"]),
                None,
                (None, 1)
            )
        );
    }

    /// A SUBSCRIPTION THAT STOOD BEFORE THE FAILURE, LET GO OF WHILE THE
    /// RECORD WAITS, CHANGES NOTHING. The list stands; the wider query is
    /// refused; the plugin lets go of the list: the record is as it was
    /// (one failure, no short-lived one), a different query is held like
    /// any other, and the wait is still 2 s from the refusal. THE FAULTS:
    /// a let-go that ends the record for ANY kept subscription (the
    /// different query is asked for at once); and a kept one counted as
    /// short-lived (the count is 2, and the wait 4 s).
    #[test]
    fn a_subscription_that_stood_before_the_failure_and_is_let_go_of_changes_nothing_of_the_record()
    {
        let (mut m, list) = the_list_stands_and_the_wider_is_asked_for("floor-let-go");
        m.refuses(2);
        m.lets_go(list);
        let after = record(&m);
        m.subscribes("{ other }");
        let held = m.sent();
        m.pass(2000);
        m.key();
        assert_eq!(
            (after, held, m.sent()),
            (
                Some((1, 0)),
                sent_as(&[
                    "ask 1 { markets }",
                    "ask 2 { markets mine: orders }",
                    "stop 2",
                    "stop 1"
                ]),
                sent_as(&["ask 3 { other }"])
            )
        );
    }

    /// "KEPT" IS COUNTED FROM A SUBSCRIPTION'S FIRST ANSWER, AT A LET-GO
    /// TOO. The list stands for five seconds and is answered AGAIN (the
    /// driver takes an answer for a number whenever one comes); a tenth
    /// of a second later its plugin lets go of it. It was kept: no row
    /// begins, and the same query asked again is asked for at once. THE
    /// FAULT: the time of a subscription's LAST answer in place of its
    /// first: let go of a moment after an answer, it counts as
    /// short-lived, and the same query asked again is held.
    #[test]
    fn a_subscription_that_stood_long_and_was_answered_again_a_moment_ago_is_no_short_lived_one() {
        let mut m = Live::made("kept-from-first");
        let list = m.subscribes(LIST);
        m.answers(1);
        m.pass(5000);
        m.answers(1);
        m.pass(100);
        m.lets_go(list);
        m.subscribes(LIST);
        assert_eq!(
            (record(&m), m.sent()),
            (
                None,
                sent_as(&["ask 1 { markets }", "stop 1", "ask 2 { markets }"])
            )
        );
    }

    /// ANOTHER APP'S PLUGIN, in the driver's broker: the bank's.
    fn the_banks_plugin(m: &mut Live) -> Fake {
        let bank = Fake::streams();
        m.driver.broker.add_plugin("bank", Box::new(bank.clone()));
        m.driver.settle();
        bank
    }

    /// The bank's plugin subscribes to `query` of its own accord, as its
    /// request `number`; or (`query` none) lets go of that request.
    fn the_bank(m: &mut Live, bank: &Fake, number: u64, query: Option<&str>) {
        bank.will_say(match query {
            Some(query) => Envelope {
                instance: bank.instance(),
                request: number,
                to: HOST.to_string(),
                method: "subscribe".to_string(),
                body: psio::to_pssz(&(host::Query::pql(query.as_bytes().to_vec()),)),
                ..Envelope::default()
            },
            None => Envelope {
                instance: bank.instance(),
                to: HOST.to_string(),
                method: psibase_client_plugin::envelope::CANCEL.to_string(),
                body: psio::to_pssz(&number),
                ..Envelope::default()
            },
        });
        m.driver.broker.notify("bank", "poke", vec![]);
        m.driver.settle();
    }

    /// The bank's record of what came to nothing, as [`record`] tells the
    /// market's.
    fn the_banks_record(m: &Live) -> Option<(u32, u32)> {
        m.driver
            .failed_subs
            .get("bank")
            .map(|failed| (failed.count, failed.short))
    }

    /// A RECORD IS ITS OWN APP'S: ANOTHER APP'S SUBSCRIPTION DOES NOT END
    /// IT. The market's list is refused. After that a subscription of the
    /// bank's is answered and stands for a second, and the head moves: the
    /// market's record is still there. THE FAULT: a head at which a kept
    /// subscription of any app ends every record.
    #[test]
    fn another_apps_kept_subscription_does_not_end_an_apps_record() {
        let mut m = Live::made("floor-other-app");
        let bank = the_banks_plugin(&mut m);
        m.subscribes(LIST);
        m.refuses(1);
        m.pass(1);
        the_bank(&mut m, &bank, 7, Some("{ accounts }"));
        m.answers(2);
        m.pass(1000);
        the_head_moves(&mut m, 11);
        assert_eq!(
            (record(&m), m.sent()),
            (
                Some((1, 0)),
                sent_as(&["ask 1 { markets }", "stop 1", "ask 2 { accounts }"])
            )
        );
    }

    /// AND A HELD CALL KEEPS ITS OWN APP'S RECORD ONLY. The market's list
    /// is refused and its plugin's next one is held. The bank's first
    /// subscription is answered and let go of at once (a record of the
    /// bank's); its next, another query, is answered after that and
    /// stands for a second. The head moves: THE BANK'S RECORD IS OVER,
    /// though a call of the market's is held, and the market's is as it
    /// was. THE FAULT: a held call of any app's that keeps every record.
    #[test]
    fn a_held_call_keeps_the_record_of_its_own_app_and_of_no_other() {
        let mut m = Live::made("floor-held-other-app");
        let bank = the_banks_plugin(&mut m);
        m.refused();
        the_bank(&mut m, &bank, 7, Some("{ accounts }"));
        m.answers(2);
        the_bank(&mut m, &bank, 7, None);
        let before = the_banks_record(&m);
        m.pass(1);
        the_bank(&mut m, &bank, 8, Some("{ balances }"));
        m.answers(3);
        m.pass(1000);
        the_head_moves(&mut m, 11);
        assert_eq!(
            (
                before,
                the_banks_record(&m),
                record(&m),
                m.driver.held.len()
            ),
            (Some((1, 1)), None, Some((1, 0)), 1)
        );
    }

    // A SUBSCRIPTION THAT ENDS AT THE SOCKET is asked what one let go of
    // is asked ([`Driver::socket_event`]): one that was answered after
    // its app's record and kept says the record is over when it stops
    // being followed, whatever stopped it. No other does, and none is
    // counted as short-lived for it. (ON THE PLAYED SOCKET the test says
    // the socket's word, as the program's socket says it when a newer
    // subscription of a service is sent: `events.rs`.)

    const THIRD: &str = "{ markets mine: orders first: market }";

    /// What the event socket says of a subscription whose place a newer
    /// one of its service took; of one the node no longer keeps the blocks
    /// for; and of every one it had when its connection was lost.
    fn replaced() -> String {
        failure(kind::HOST, "replaced by a newer subscription")
    }
    fn not_kept_by_the_node() -> String {
        failure(
            kind::RESET,
            "the node no longer keeps the blocks since the answer",
        )
    }
    fn lost() -> String {
        failure(kind::LOST, "the connection was lost")
    }

    /// The event socket says that the subscription `sub` is over, in the
    /// words `reason`.
    fn ends_at_the_socket(m: &mut Live, sub: u32, reason: String) {
        m.socket_says(events::Event::Ended { sub, reason });
    }

    /// The words of each failure the plugin's request `number` was
    /// answered.
    fn failed_in(m: &Live, number: u64) -> Vec<String> {
        let replies = m.plugin.replies(number);
        let failures = replies.iter().filter(|(how, _)| how == ERROR);
        failures
            .map(|(_, said)| psio::from_pssz::<String>(said).unwrap_or_default())
            .collect()
    }

    /// THE ROW, THEN THE WIDER QUERY. The list (the subscription 1) is
    /// answered and let go of at once: the market's record, a count of 1
    /// and a row of 1. `holds`: the plugin asks the list again at once,
    /// which is held. A millisecond later it asks the wider query (2),
    /// which is answered; `stands`: and stands for the kept time. What the
    /// socket was sent is looked at. The numbers of the plugin's requests:
    /// the held one (0: none) and the wider one.
    fn the_row_then_the_wider(name: &str, stands: bool, holds: bool) -> (Live, u64, u64) {
        let mut m = Live::made(name);
        let list = m.subscribes(LIST);
        m.answers(1);
        m.lets_go(list);
        let same = if holds { m.subscribes(LIST) } else { 0 };
        m.pass(1);
        let wider = m.subscribes(WIDER);
        m.answers(2);
        if stands {
            m.pass(KEPT_MS);
        }
        m.sent();
        (m, same, wider)
    }

    /// ONE THAT WAS ANSWERED AFTER THE RECORD AND KEPT ENDS THE RECORD WHEN
    /// A NEWER ONE TAKES ITS PLACE. The row, and the wider query answered
    /// after it and kept. The plugin subscribes to a third query, and the
    /// socket says that the wider one is over: THE RECORD IS OVER, the
    /// wider one's call is failed in the socket's words, and the row's
    /// query asked again is asked of the node at once. THE FAULT: an end
    /// at the socket that asks nothing: the record stays, and the row's
    /// query asked again is held.
    #[test]
    fn a_kept_subscription_answered_after_the_record_ends_it_when_a_newer_one_takes_its_place() {
        let (mut m, _, wider) = the_row_then_the_wider("end-replaced", true, false);
        m.subscribes(THIRD);
        ends_at_the_socket(&mut m, 2, replaced());
        let over = record(&m);
        m.subscribes(LIST);
        assert_eq!(
            (over, failed_in(&m, wider), m.sent(), m.driver.held.len()),
            (
                None,
                vec![replaced()],
                sent_as(&[
                    "ask 3 { markets mine: orders first: market }",
                    "ask 4 { markets }"
                ]),
                0
            )
        );
    }

    /// ONE THAT ENDS AT THE SOCKET BEFORE IT WAS KEPT ENDS NOTHING, AND IS
    /// NOT COUNTED AS SHORT-LIVED. The same, and the third query takes the
    /// wider one's place as soon as the wider one was answered. The record
    /// is as it was (a count of 1, a row of 1), and the row's query asked
    /// again is held: the node is not asked. THE FAULTS: an end at the
    /// socket that ends the record whatever ended (the row's query is
    /// asked for at once); and one counted as a let-go is (a row of 2).
    #[test]
    fn a_subscription_that_ends_at_the_socket_before_it_was_kept_ends_nothing_and_counts_nothing() {
        let (mut m, _, wider) = the_row_then_the_wider("end-not-kept", false, false);
        m.subscribes(THIRD);
        ends_at_the_socket(&mut m, 2, replaced());
        let again = m.subscribes(LIST);
        assert_eq!(
            (
                record(&m),
                failed_in(&m, wider),
                m.sent(),
                m.driver.held.len(),
                m.plugin.replies(again).len()
            ),
            (
                Some((1, 1)),
                vec![replaced()],
                sent_as(&["ask 3 { markets mine: orders first: market }"]),
                1,
                0
            )
        );
    }

    /// ONE THAT WAS FIRST ANSWERED BEFORE THE RECORD ENDS NOTHING WHEN IT
    /// ENDS AT THE SOCKET, however long it was kept. The list stands; the
    /// wider query is refused, and the plugin's next one is held. A
    /// moment after the wait passes that one on, which takes the list's
    /// place: the socket says that the list is over. THE RECORD IS STILL
    /// THERE: refused again, the count is 2, a moment 2 s later is inside
    /// the doubled wait, and one 2 s after that passes on. THE FAULT: an
    /// end at the socket that ends the record whatever ended: the second
    /// refusal counts from one, and the moment 2 s later has the node
    /// asked.
    #[test]
    fn a_subscription_first_answered_before_the_record_ends_nothing_when_it_ends_at_the_socket() {
        let (mut m, list) = the_list_stands_and_the_wider_is_asked_for("end-stood-before");
        m.will_subscribe(WIDER);
        m.refuses(2);
        m.sent();
        m.pass(2000);
        m.key();
        let passed_on = m.sent();
        ends_at_the_socket(&mut m, 1, replaced());
        let after = (record(&m), failed_in(&m, list));
        m.will_subscribe(WIDER);
        m.refuses(3);
        m.sent();
        let again = record(&m);
        m.pass(2000);
        m.key();
        let inside_the_doubled = m.sent();
        m.pass(2000);
        m.key();
        assert_eq!(
            (passed_on, after, again, inside_the_doubled, m.sent()),
            (
                sent_as(&["ask 3 { markets mine: orders }"]),
                (Some((1, 0)), vec![replaced()]),
                Some((2, 0)),
                sent_as(&[]),
                sent_as(&["ask 4 { markets mine: orders }"])
            )
        );
    }

    /// A KEPT ONE THAT ENDS AT THE SOCKET WHILE A CALL OF THE APP'S IS HELD
    /// ENDS NOTHING. The row; the plugin asks the list again at once,
    /// which is held; the wider query is answered after the record and
    /// kept. A third query takes its place. The record is as it was, the
    /// held call is still held and unanswered, and the list asked once
    /// more is held too: the node is not asked for it. THE FAULT: an end
    /// at the socket that ends the record whatever is held.
    #[test]
    fn a_kept_subscription_that_ends_at_the_socket_while_a_call_is_held_ends_nothing() {
        let (mut m, same, wider) = the_row_then_the_wider("end-held", true, true);
        m.subscribes(THIRD);
        ends_at_the_socket(&mut m, 2, replaced());
        let more = m.subscribes(LIST);
        assert_eq!(
            (
                record(&m),
                failed_in(&m, wider),
                m.sent(),
                m.driver.held.len(),
                m.plugin.replies(same).len(),
                m.plugin.replies(more).len()
            ),
            (
                Some((1, 1)),
                vec![replaced()],
                sent_as(&["ask 3 { markets mine: orders first: market }"]),
                2,
                0,
                0
            )
        );
    }

    /// THE SOCKET'S OTHER ENDS, AND THE SAME RULE. The row, and the wider
    /// query answered after it and kept. THE NODE NO LONGER KEEPS THE
    /// BLOCKS SINCE ITS ANSWER: the record is over, the call is failed in
    /// the socket's words, and the row's query asked again is asked of
    /// the node at once. And where THE CONNECTION IS LOST, and the socket
    /// ends what it had: the same. THE FAULT: only one whose place a newer
    /// one took is asked.
    #[test]
    fn a_kept_subscription_the_socket_ends_otherwise_ends_the_record_too() {
        let (mut m, _, wider) = the_row_then_the_wider("end-gap", true, false);
        ends_at_the_socket(&mut m, 2, not_kept_by_the_node());
        let no_blocks = (record(&m), failed_in(&m, wider));
        m.subscribes(LIST);
        let (mut n, _, widers) = the_row_then_the_wider("end-lost", true, false);
        ends_at_the_socket(&mut n, 2, lost());
        let no_connection = (record(&n), failed_in(&n, widers));
        n.subscribes(LIST);
        assert_eq!(
            (no_blocks, m.sent(), no_connection, n.sent()),
            (
                (None, vec![not_kept_by_the_node()]),
                sent_as(&["ask 3 { markets }"]),
                (None, vec![lost()]),
                sent_as(&["ask 3 { markets }"])
            )
        );
    }

    /// A HELD CALL THAT A MOMENT PASSES ON, WHERE IT TAKES THE PLACE AT THE
    /// SOCKET OF ONE THAT WAS ANSWERED AFTER THE RECORD AND KEPT, ENDS THE
    /// RECORD THERE: the person asked for it. The row; the list asked
    /// again is held; the wider query is answered after the record and
    /// stands. A moment after the wait passes the held list on, and the
    /// socket says that the wider one is over: THE RECORD IS NONE. The
    /// list is answered and let go of at once again: A NEW RECORD, a count
    /// of 1 and a row of 1, and the list asked once more waits the first
    /// wait: a moment 2 s later passes it on. THE FAULT: an end at the
    /// socket that asks nothing: the record stays, the let-go counts on
    /// it (a count of 2, a row of 2), and the moment 2 s later is inside
    /// the doubled wait.
    #[test]
    fn a_held_call_a_moment_passes_on_ends_the_record_where_it_takes_a_kept_ones_place() {
        let (mut m, same, _) = the_row_then_the_wider("end-road", true, true);
        m.pass(2000);
        m.key();
        let passed_on = m.sent();
        ends_at_the_socket(&mut m, 2, replaced());
        let over = record(&m);
        m.answers(3);
        m.lets_go(same);
        let anew = record(&m);
        m.subscribes(LIST);
        m.sent();
        m.pass(2000);
        m.key();
        assert_eq!(
            (passed_on, over, anew, m.sent()),
            (
                sent_as(&["ask 3 { markets }"]),
                None,
                Some((1, 1)),
                sent_as(&["ask 4 { markets }"])
            )
        );
    }

    /// ... AND WITH TWO HELD: A MOMENT'S PASSING ON IS ONE EVENT FOR THE
    /// RECORD. The same, with the list asked for twice while it is held:
    /// two calls are held. The moment passes BOTH on, each when its turn
    /// comes; what the socket says of them is heard after that. It says
    /// that the wider one is over (the first took its place) and that the
    /// first is (the second took its): the record is none when the wider
    /// one ends, nothing is held, and the first is failed in the socket's
    /// words. THE FAULT: a moment that passes on only the first of what
    /// is held: a call of the app's is held when the wider one ends, and
    /// the record stays.
    #[test]
    fn a_moment_that_passes_two_held_calls_on_is_one_event_for_the_record() {
        let (mut m, first, _) = the_row_then_the_wider("end-road-two", true, true);
        m.subscribes(LIST);
        let held = m.driver.held.len();
        m.pass(2000);
        m.key();
        let passed_on = (m.sent(), m.driver.held.len());
        ends_at_the_socket(&mut m, 2, replaced());
        let over = record(&m);
        ends_at_the_socket(&mut m, 3, replaced());
        assert_eq!(
            (held, passed_on, over, failed_in(&m, first), record(&m)),
            (
                2,
                (sent_as(&["ask 3 { markets }", "ask 4 { markets }"]), 0),
                None,
                vec![replaced()],
                None
            )
        );
    }

    #[test]
    fn a_held_subscription_its_plugin_lets_go_of_is_dropped_and_never_asked_for() {
        let mut m = Live::made("held-dropped");
        let next = m.refused();
        m.lets_go(next);
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        assert!(m.plugin.replies(next).is_empty());
        // (That moment came after the wait: what the plugin asks from here is asked for at once.)
        m.subscribes(WIDER);
        assert_eq!(m.sent(), ["ask 2 { markets mine: orders }"]);

        // ITS ASKER ENDED while it was held (the plugin was started again): nobody waits for it, and
        // it is not asked for.
        let mut m = Live::made("held-ended");
        m.refused();
        m.driver
            .broker
            .add_plugin(MARKET, Box::new(Fake::streams()));
        m.driver.settle();
        m.pass(2000);
        m.key();
        assert_eq!(m.sent(), NOTHING);

        // IT IS OFF THE LIST AT ONCE, not only passed over at the next moment: a plugin that asks
        // and lets go in turn while it is held leaves nothing there.
        let mut m = Live::made("held-dropped-list");
        let next = m.refused();
        m.lets_go(next);
        assert!(m.driver.held.is_empty());
    }

    #[test]
    fn the_wait_alone_passes_nothing_on_and_a_moment_after_it_lets_through_what_it_causes() {
        // A plugin that pauses by itself for as long as the wait before it subscribes again is held
        // all the same.
        let mut m = Live::made("held-late");
        m.subscribes(LIST);
        m.refuses(1);
        m.sent();
        m.pass(2000);
        m.subscribes(LIST);
        assert_eq!(m.sent(), NOTHING);
        m.key();
        assert_eq!(m.sent(), ["ask 2 { markets }"]);

        // A moment at which nothing is held yet: inside the wait what it causes is held; after it,
        // asked for at once.
        let mut m = Live::made("held-caused");
        m.subscribes(LIST);
        m.refuses(1);
        m.sent();
        m.pass(1000);
        m.key();
        let early = m.subscribes(LIST);
        assert_eq!(m.sent(), NOTHING);
        m.lets_go(early);
        m.pass(1000);
        m.key();
        m.subscribes(LIST);
        assert_eq!(m.sent(), ["ask 2 { markets }"]);
    }

    #[test]
    fn a_subscription_let_go_of_before_any_answer_and_one_the_node_ended_count_nothing() {
        // LET GO OF BEFORE ANY ANSWER: nothing is known of its answer. The same query is asked for
        // at once, as often as the plugin does that.
        let mut m = Live::made("let-go-unanswered");
        for sub in 1..=9 {
            let asked = m.subscribes(LIST);
            m.lets_go(asked);
            assert_eq!(
                m.sent(),
                [format!("ask {sub} {{ markets }}"), format!("stop {sub}")]
            );
        }
        // ENDED BY THE NODE: its call fails with the node's reason, and the next is asked for at once.
        let asked = m.subscribes(LIST);
        m.answers(10);
        m.driver.socket_event(events::Event::Ended {
            sub: 10,
            reason: failure(kind::HOST, "the node ended it"),
        });
        m.driver.settle();
        assert_eq!(m.heard(asked, ERROR), 1);
        m.subscribes(LIST);
        assert_eq!(m.sent(), ["ask 10 { markets }", "ask 11 { markets }"]);
    }

    #[test]
    fn the_chains_head_is_never_held_and_letting_go_of_it_counts_nothing() {
        let head = || host::Query {
            content_type: host::HEAD.to_string(),
            body: Vec::new(),
        };
        let mut m = Live::made("head");
        // Answered by the host at once and let go of at once, nine times over: no row.
        for _ in 0..9 {
            let asked = m.subscribes_to(head());
            m.lets_go(asked);
        }
        m.sent();
        m.subscribes(LIST);
        assert_eq!(m.sent(), ["ask 10 { markets }"]);
        // While every query of the app's is held, the head is answered all the same.
        m.will_subscribe(LIST);
        m.refuses(10);
        let asked = m.subscribes_to(head());
        assert_eq!(m.heard(asked, NEXT), 1);
        assert_eq!(m.sent(), ["stop 10"]);
    }

    #[test]
    fn the_loop_of_a_query_answered_and_let_go_of_at_once_does_not_turn_and_its_wait_doubles_to_a_minute(
    ) {
        let mut m = Live::made("loop-let-go");
        let mut turn = m.subscribes(LIST);
        m.answers(1);
        // The plugin cannot use the answer: it lets go and subscribes again at once, 200 times over.
        for _ in 0..200 {
            m.lets_go(turn);
            turn = m.subscribes(LIST);
        }
        // THE NODE WAS ASKED ONCE, and that one was ended there.
        assert_eq!(m.sent(), ["ask 1 { markets }", "stop 1"]);
        // From here the loop turns with the person: once at each moment, and not before the wait
        // since the last turn is over.
        for (i, wait) in [2000, 4000, 8000, 16_000, 32_000, 60_000, 60_000]
            .into_iter()
            .enumerate()
        {
            let sub = i as u32 + 2;
            m.pass(wait / 2);
            m.key();
            assert_eq!(m.sent(), NOTHING, "inside the wait of {wait} ms");
            m.pass(wait / 2);
            m.key();
            assert_eq!(
                m.sent(),
                [format!("ask {sub} {{ markets }}")],
                "after {wait} ms"
            );
            m.answers(sub);
            m.lets_go(turn);
            turn = m.subscribes(LIST);
            assert_eq!(m.sent(), [format!("stop {sub}")]);
        }
    }

    #[test]
    fn the_loop_of_an_answer_that_cannot_be_read_with_what_its_query_was_compiled_with_does_not_turn(
    ) {
        use crate::pql::tests::{answer_of_upgraded, schema_of_root};
        let runtime = never_run();
        let _entered = runtime.enter();
        let mut m = Live::made("loop-unread");
        let door = || crate::pql::Door::Pql(crate::pql::published(&schema_of_root()).unwrap());
        let thing = || host::Query::graphql("{ thing(id: 7) { id } }");
        m.driver.node.doors.set(MARKET, door());
        let first = m.subscribes_to(thing());
        assert_eq!(m.sent().len(), 1);
        // The service answers what the query was not compiled for (it was upgraded). The plugin
        // asks again at once.
        m.number += 1;
        let next = m.number;
        m.plugin.will_say(m.request(next, thing()));
        let unread = answer_of_upgraded(&m.queries[&1]);
        m.driver.socket_event(events::Event::Answer {
            sub: 1,
            block: 10,
            status: 200,
            body: unread,
            carried: None,
        });
        // (The schema held is forgotten with that answer. Here it is known again by the time the
        // plugin's next subscription is looked at, so nothing but the hold keeps that one back.)
        m.driver.node.doors.set(MARKET, door());
        m.driver.settle();
        assert!(refusal(&m.plugin, first).starts_with("refused: "));
        // ITS NEXT ONE IS HELD: nothing is asked, however far the clock is moved.
        assert_eq!(m.sent(), ["stop 1"]);
        m.pass(1000);
        m.key();
        m.pass(A_DAY);
        m.driver.settle();
        assert_eq!(m.sent(), NOTHING);
        assert!(m.plugin.replies(next).is_empty());
        // A moment after the wait: asked for, once.
        m.key();
        m.key();
        assert_eq!(m.sent().len(), 1);

        // THE SCHEMA IS NOT KNOWN AGAIN when the plugin asks again: its subscription is held all
        // the same, BEFORE anything is asked of the node for it, and a moment after the wait has
        // it asked for (the schema is known by then).
        let mut m = Live::made("loop-unread-schema");
        m.driver.node.doors.set(MARKET, door());
        m.subscribes_to(thing());
        m.sent();
        m.number += 1;
        m.plugin.will_say(m.request(m.number, thing()));
        let unread = answer_of_upgraded(&m.queries[&1]);
        m.answers_with(1, unread);
        m.sent();
        m.pass(2000);
        m.driver.node.doors.set(MARKET, door());
        m.key();
        assert_eq!(m.sent().len(), 1);
    }

    /// ONE WHOSE QUERY COULD NOT BE MADE READY came to nothing, as the
    /// browser's host has it: GraphQL text for a service of which it cannot
    /// be learned how it takes a query (nothing listens where the node is
    /// said to be). Its call fails, and the app's next subscription is held
    /// whatever it asks. (The driver runs until the first call was told:
    /// the request for the door has to fail first.)
    #[tokio::test]
    async fn a_subscription_whose_query_could_not_be_made_ready_fails_and_the_apps_next_one_is_held(
    ) {
        let mut m = Live::made("not-ready");
        let first = m.subscribes_to(host::Query::graphql(LIST));
        // The plugin keeps a subscription up: it asks again the moment one fails (in bytes this
        // time, for which nothing is to be learned).
        let next = m.will_subscribe(WIDER);
        let end = Instant::now() + Duration::from_secs(60);
        while m.plugin.replies(first).is_empty() && Instant::now() < end {
            m.driver.step(Duration::from_millis(50)).await;
        }
        m.driver.settle();
        assert_eq!(m.heard(first, ERROR), 1);
        assert!(m.plugin.replies(next).is_empty());
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), ["ask 1 { markets mine: orders }"]);
    }

    #[test]
    fn a_guests_subscription_is_failed_at_once_the_first_time_and_held_like_any_other_after() {
        let mut m = Live::of("guest", "", true);
        m.driver.node.token.set(Some("a guest's token".to_string()));
        // The plugin keeps its subscription up: it asks again the moment one fails.
        let (first, second) = (m.number + 1, m.number + 2);
        m.number = second;
        let list = || host::Query::pql(LIST.as_bytes().to_vec());
        m.plugin.will_say(m.request(first, list()));
        m.driver.broker.notify(MARKET, "poke", vec![]);
        m.plugin.will_say(m.request(second, list()));
        m.driver.settle();
        // THE FIRST IS FAILED AT ONCE, in the words; the one made on hearing that is held, unanswered.
        assert_eq!(refusal(&m.plugin, first), GUESTS_WORDS);
        assert!(m.plugin.replies(second).is_empty());
        // Inside the wait a moment fails nothing; nor does the clock, however far it is moved.
        m.pass(1000);
        m.key();
        m.pass(A_DAY);
        m.driver.settle();
        assert!(m.plugin.replies(second).is_empty());
        // A moment after the wait: the one held is failed in the same words, once.
        m.key();
        m.key();
        assert_eq!(refusal(&m.plugin, second), GUESTS_WORDS);

        // ONE OF TWO THAT ARE HELD, let go of when the other is answered, is not answered.
        let one = m.subscribes(LIST);
        let other = m.subscribes(LIST);
        // (The wait is the next longer one: 4 s.)
        m.pass(2000);
        m.key();
        assert!(m.plugin.replies(one).is_empty());
        m.will_let_go(other);
        m.pass(2000);
        m.key();
        assert_eq!(refusal(&m.plugin, one), GUESTS_WORDS);
        assert!(m.plugin.replies(other).is_empty());
        // Two that are held and wanted are both failed at that one moment.
        let one = m.subscribes(LIST);
        let other = m.subscribes(LIST);
        m.pass(8000);
        m.key();
        assert_eq!(refusal(&m.plugin, one), GUESTS_WORDS);
        assert_eq!(refusal(&m.plugin, other), GUESTS_WORDS);
    }

    #[test]
    fn an_app_that_has_no_view_of_its_own_here_is_passed_on_by_a_moment_of_any_view_after_its_own_wait(
    ) {
        // The plugin of `names` runs because another app's plugin addressed it: it has no view at
        // any terminal. Its subscription is refused, and it asks again at once.
        let mut m = Live::made("no-view");
        let names = Fake::streams();
        m.driver.broker.add_plugin("names", Box::new(names.clone()));
        m.driver.settle();
        let subscribe = |number: u64| Envelope {
            instance: names.instance(),
            request: number,
            to: HOST.to_string(),
            method: "subscribe".to_string(),
            body: psio::to_pssz(&(host::Query::pql(b"{ names }".to_vec()),)),
            ..Envelope::default()
        };
        names.will_say(subscribe(1));
        m.driver.broker.notify("names", "poke", vec![]);
        m.driver.settle();
        names.will_say(subscribe(2));
        m.refuses(1);
        assert_eq!(m.sent(), ["ask 1 { names }", "stop 1"]);
        // Inside ITS wait a moment of the market's view asks nothing; after it, once.
        m.pass(1000);
        m.key();
        assert_eq!(m.sent(), NOTHING);
        m.pass(1000);
        m.key();
        m.key();
        assert_eq!(m.sent(), ["ask 2 { names }"]);
    }

    /// "Not live", with the reason in the bar's words: they name the wait,
    /// for an action inside it passes nothing on.
    fn on_hold() -> Connection {
        Connection::NotLive("updates are on hold: act here after a short wait".to_string())
    }

    /// A HELD SUBSCRIPTION IS SAID where its app is in front: from the hold
    /// until it is passed on AND answered the bar says "not live" and why,
    /// and "live" again after. Of another app nothing is said. THE WORDS
    /// ARE TRUE INSIDE THE WAIT TOO, where they are first said. (The fault
    /// for the words: the sentence "until your next action here", which
    /// is not so inside the wait.)
    #[test]
    fn where_its_app_is_in_front_a_held_subscription_is_said_from_the_hold_until_it_is_passed_on_and_answered(
    ) {
        let mut m = Live::made("said-held");
        m.live();
        // Asked and not held: the socket's word.
        m.subscribes(LIST);
        assert_eq!(m.said(), Connection::Live);
        m.will_subscribe(LIST);
        m.refuses(1);
        // HELD: not live, and why. Where another app is in front the bar says the socket's word.
        assert_eq!(m.said(), on_hold());
        assert_eq!(m.driver.said_to("shop"), Connection::Live);
        // PASSED ON AND NOT YET ANSWERED: nothing is followed yet.
        m.pass(2000);
        m.key();
        assert_eq!(m.said(), on_hold());
        // ANSWERED: live again.
        m.answers(2);
        assert_eq!(m.said(), Connection::Live);
    }

    /// ONLY A CALL SOMEBODY STILL WAITS FOR IS SAID. One that was passed on
    /// and then REFUSED AGAIN, where its plugin does not ask again, is not.
    #[test]
    fn a_subscription_that_was_passed_on_and_then_failed_is_said_no_longer() {
        let mut m = Live::made("said-refused");
        m.live();
        m.refused();
        m.pass(2000);
        m.key();
        m.refuses(2);
        assert_eq!(m.said(), Connection::Live);
        // (At the next moment that passes on it is off the list of those waited for.)
        m.pass(4000);
        m.key();
        assert!(m.driver.passed_on.is_empty());
    }

    /// Nor is one that was passed on and that its plugin LET GO OF before
    /// its answer.
    #[test]
    fn a_subscription_that_was_passed_on_and_then_let_go_of_is_said_no_longer() {
        let mut m = Live::made("said-let-go");
        m.live();
        let next = m.refused();
        m.pass(2000);
        m.key();
        m.lets_go(next);
        assert_eq!(m.said(), Connection::Live);
    }

    /// Nor is a held one WHOSE ASKER ENDED (the plugin was started again,
    /// and asks nothing yet).
    #[test]
    fn a_held_subscription_whose_asker_ended_is_said_no_longer() {
        let mut m = Live::made("said-ended");
        m.live();
        m.refused();
        m.driver
            .broker
            .add_plugin(MARKET, Box::new(Fake::streams()));
        m.driver.settle();
        assert_eq!(m.said(), Connection::Live);
    }

    /// NOT A GUEST'S: nothing of a service is followed for a guest at all,
    /// and its plugin was told so. And WHILE THE SOCKET'S OWN WORD IS NOT
    /// "LIVE", that word is what the bar says: the hold is not what is
    /// wrong then.
    #[test]
    fn a_hold_is_not_said_to_a_guest_and_not_where_the_sockets_own_word_is_not_live() {
        let mut m = Live::of("said-guest", "", true);
        m.driver.node.token.set(Some("a guest's token".to_string()));
        m.live();
        // (The first is failed at once; the second is held.)
        m.subscribes(LIST);
        m.subscribes(LIST);
        assert_eq!(m.said(), Connection::Live);

        let mut m = Live::made("said-socket");
        m.refused();
        for word in [
            Connection::Quiet,
            Connection::Connecting,
            Connection::Reconnecting("the node is gone".to_string()),
            Connection::NotLive("the node is busy".to_string()),
        ] {
            m.driver.connection = word.clone();
            assert_eq!(m.said(), word);
        }
    }
}
