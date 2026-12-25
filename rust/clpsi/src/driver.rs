//! What drives a broker in clpsi: the host's services (the network, the
//! event socket, the vault, the device's storage, the user) behind the
//! broker's host calls, and the loop that waits for whichever comes next.
//!
//! One driver is one session: one user on one network.

use crate::apps::Apps;
use crate::config::{write_private, Home};
use crate::events::{self, Connection, Head};
use crate::node::Node;
use crate::vaultd::VaultClient;
use crate::views::{SeatId, Views};
use anyhow::{anyhow, Result};
use psibase::{AccountNumber, MethodNumber, TimePointSec, Transaction};
use psibase_broker::broker::{
    Asker, Broker, HostCall, Kind, Presentation, Submit, TxAction, DISMISS, PRESENT,
};
use psibase_client_plugin::envelope::{NEXT, OK};
use psibase_client_plugin::host::{self, api::args, Evidence};
use psibase_client_plugin::names;
use psibase_client_plugin::store::Store;
use psibase_client_plugin::term::{self, Frame};
use psibase_client_plugin::{failure, kind};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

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
const NOT_TRIED: &str = "the node did not try the transaction, so nothing was applied";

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
    /// The tapos a transaction waited for.
    Tapos {
        id: u64,
        result: Result<psibase::HeadTapos>,
    },
    /// A transaction's actions with their arguments decoded, for the
    /// question that is asked before it is signed.
    Described {
        id: u64,
        app: String,
        lines: Vec<String>,
    },
    /// A subscription that was held back is due.
    Subscribe(events::Command),
    /// A read's answer came under the block it was asked for and waits
    /// for the event socket to say that block ([`answer_at_least`]): the
    /// socket is opened if there is none.
    BlockAwaited,
    /// The block the answer to a read of `app`'s plugin was given with
    /// (none: the node said no block), and the block it was asked for
    /// ([`Driver::judged`]).
    Judged {
        app: String,
        asked: u32,
        answered: Option<u32>,
    },
    /// A plugin's call that waited to learn how its service takes a
    /// query ([`crate::pql`]): that is known now.
    DoorKnown(HostCall),
    /// What asking for `app`'s client plugin file again came to
    /// ([`Driver::entered`]). `seen`: the highest block the node had told
    /// of when it was asked (`Driver::sites_seen`); `forks`: how often the
    /// chain had switched forks by then.
    Asked {
        app: String,
        seen: u32,
        forks: u64,
        answer: Result<crate::apps::Again>,
    },
    /// A transaction of this session was applied: what its reply said.
    AppliedAt(LastApplied),
    /// Whether the node still takes this client's key for the signed-in
    /// account (asked once, when a session with an unlocked key starts).
    KeyChecked(bool),
    /// The verify services an app's plugin may name in evidence, as the
    /// chain says (or why that could not be read).
    Verifiers {
        app: String,
        list: Result<Vec<AccountNumber>>,
    },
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
    host::KEY_VERIFIERS
        .iter()
        .any(|name| account_said(name) == Some(account))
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
    /// It has code: its code row's hash is one, and not that of a row
    /// without code (`setcode`'s `code(account)`, `codeHash`).
    pub has_code: bool,
    /// Its code row is flagged as a verify service ([`VERIFY_FLAG`] among
    /// the row's `flags`).
    pub verifies: bool,
}

/// The name `setcode`'s query gives the verify flag of a code row (the
/// chain's `CodeRow::IS_VERIFY`; packages/system/SetCode/src/RSetCode.cpp).
pub const VERIFY_FLAG: &str = "isVerify";

/// `app`'s own VALIDATOR: its sub-account 255
/// (`psibase::app_folder::VALIDATOR_SUB`), the account an app folder's
/// `server/validate.wasm` is the code of. None for an account that is
/// itself a sub-account: that is no app, and "its" 255 is its primary's.
pub fn own_validator(app: AccountNumber) -> Option<AccountNumber> {
    use psibase::app_folder::{code_account, VALIDATOR_SUB};
    (app.value != 0 && !app.is_subaccount()).then(|| code_account(app, VALIDATOR_SUB))
}

/// Whether `hash` (a code row's `codeHash` as `setcode` says it: 64 hex
/// digits) is the hash of code: not the zeros of a row without code
/// (`setcode.setFlags` writes such a row), and not something else.
fn is_code(hash: &str) -> bool {
    hash.len() == 64
        && hash.bytes().all(|digit| digit.is_ascii_hexdigit())
        && hash.bytes().any(|digit| digit != b'0')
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
/// exists, that it has code, and that its code row is flagged as a verify
/// service (`validator`: [`ValidatorNow`]). It needs no owner and no
/// package (an app folder's deploy records none), because the chain
/// itself ties that account to the app: only the primary account makes
/// its sub-account (`accounts.preapproveAcc`, `newAccount`); a
/// sub-account's code is authorised only by itself or its primary
/// (`setcode.authCode`); and the verify flag is set by `setcode` alone
/// (`setcode.setFlags`: the network's own authority). No other
/// sub-account is ever on a list: not another number of the app's, and
/// not what a package lists ([`package_services`]).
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
    if validator.exists && validator.has_code && validator.verifies {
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
                format!(r#"query {{ code(account: "{account}") {{ codeHash flags }} }}"#),
            )
            .await?;
            let code = &row["code"];
            validator.has_code = code["codeHash"].as_str().is_some_and(is_code);
            validator.verifies = code["flags"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|flag| flag.as_str() == Some(VERIFY_FLAG));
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

/// Whether the node's words say that a sequenced transaction's sequence is
/// not above its account's last: Accounts' refusal of a trial, and
/// RTransact's two answers for one that was waiting (PUSH-LEVELS.md).
fn is_sequence_refusal(words: &str) -> bool {
    words.contains("is not above the last of ")
        || words.contains("or another of its account with the same sequence, was applied")
        || words.contains("A later transaction of this account was applied")
}

/// The account's last sequence, where a push was refused in the words of
/// Accounts (`transaction sequence S is not above the last of <account>,
/// L: ...`): `Some(L)`. `Some(0)` for the other refusals of a sequence,
/// which do not name it; `None` if the push was not refused for its
/// sequence.
fn sequence_refusal_of(pushed: &Result<crate::node::PushAnswer>) -> Option<u32> {
    let words = match pushed {
        Err(error) => format!("{error:#}"),
        Ok(crate::node::PushAnswer::NotTried(words)) => words.clone(),
        // (Accounts' words, inside Transact's own run of the transaction:
        // they are the refusal's text only while a callee's text is passed
        // up, the open decision of doc/consensus/host-api.md 15.6.)
        Ok(crate::node::PushAnswer::Refused(refusal)) => refusal.text.clone(),
        Ok(crate::node::PushAnswer::Answered(reply)) if reply.outcome != "ok" => {
            reply.error.clone().unwrap_or_default()
        }
        Ok(_) => return None,
    };
    if !is_sequence_refusal(&words) {
        return None;
    }
    let named = words
        .split("is not above the last of ")
        .nth(1)
        .and_then(|rest| rest.split(", ").nth(1))
        .and_then(|rest| rest.split(':').next())
        .and_then(|last| last.trim().parse::<u32>().ok());
    Some(named.unwrap_or(0))
}

fn outcome_of(
    pushed: Result<crate::node::PushAnswer>,
    txid: String,
    refused_key: &str,
) -> (Result<Vec<u8>>, Option<LastApplied>) {
    use crate::node::PushAnswer;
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
            anyhow!(
                "{}",
                failure(
                    kind::KEY_REPLACED,
                    "this account's key was replaced; sign in again"
                )
            )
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
        // not a refusal by any service, and nothing to wait for.
        Ok(PushAnswer::NotTried(words)) => (
            Err(anyhow!(
                "{}",
                failure(
                    kind::HOST,
                    format!("{NOT_TRIED}. The node's words: {words}")
                )
            )),
            None,
        ),
        Ok(PushAnswer::Answered(reply)) => match (reply.outcome.as_str(), reply.block) {
            // In a published block, which the reply names with its id.
            ("ok", Some(block)) if block.number > 0 => {
                let block = psibase_client_plugin::stamp::Stamp {
                    number: block.number,
                    id: block.id,
                };
                (
                    Ok(psio::to_pssz(&host::Applied {
                        id: txid,
                        block: Some(block.clone()),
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

/// How long an app's next subscription is held back after `failures` of
/// its subscriptions in a row came to nothing (the node refused the query,
/// the answer could not be read with what the query was compiled with, or
/// the plugin let go of the answer at once: it could not read it): 3 s,
/// then twice as long each time, at most a minute. The schedule is the
/// host's, for every plugin; a plugin asks again at once and never spins.
pub fn retry_after(failures: u32) -> Duration {
    match failures {
        0 => Duration::ZERO,
        n => Duration::from_secs((3u64 << (n - 1).min(5)).min(60)),
    }
}

/// WHAT THE EVENT SOCKET LAST SAID OF THE NODE'S BLOCKS, for a read that
/// waits for one ([`answer_at_least`]). It is told on a watch channel
/// ([`Driver::waits`]): whoever waits is woken when the socket speaks,
/// and by nothing else.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Says {
    /// The head it said last, on the connection it has (0: none yet).
    pub(crate) head: u32,
    /// It says nothing now: the connection is gone, or the node has no
    /// place for it. (Not so while it is being opened.)
    pub(crate) down: bool,
    /// How many heads it has said in all, on whichever connection: what
    /// a wait that is bounded in blocks counts ([`BLOCKS_WAITED`]).
    pub(crate) blocks: u64,
}

/// HOW MANY BLOCKS AN EARLY ANSWER WAITS FOR ITS OWN, AT MOST: counted as
/// the event socket says them, never in time. It is the 3 blocks beyond
/// which the node itself does not wait for a block (`MAX_AHEAD` in
/// rust/node/psinode-http/src/parking.rs; this client's library has the
/// number as `NEAR_BLOCKS`).
///   - An answer that is further short than this when it comes (by the
///     socket's head; where the socket has said none, by the answer's
///     own block) waits for none: it is given as it is, at once.
///   - One that waits is given as it is when the socket has said this
///     many blocks and none was its own.
/// So nobody is left waiting on a node that lags, and nobody is handed
/// an answer by a clock.
const BLOCKS_WAITED: u32 = psibase_client_plugin::stamp::NEAR_BLOCKS;

/// What a read is given to wait with, should its answer be of too early
/// a block ([`Driver::waits`]).
pub(crate) struct Waits {
    /// The app whose plugin asked: whose answer it is ([`Msg::Judged`]).
    app: String,
    tx: mpsc::UnboundedSender<Msg>,
    says: tokio::sync::watch::Receiver<Says>,
}

/// AN ANSWER THAT AN APP'S PLUGIN WAS GIVEN UNDER THE BLOCK IT WAS ASKED
/// FOR ([`Driver::behind`]): what the app shows may be without what its
/// person did last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Behind {
    /// The block the read was made for.
    pub asked: u32,
    /// The block the answer that was given is of.
    pub answered: u32,
}

/// The block `answer` says it is of, where that is below `at_least`.
fn under(answer: &psibase_client_plugin::stamp::Stamped, at_least: u32) -> Option<u32> {
    answer
        .block
        .as_ref()
        .map(|block| block.number)
        .filter(|number| *number < at_least)
}

/// A query's answer, of block `at_least` or later where one is asked for
/// (the session's own last transaction, `--at-least-block`, a plugin's
/// `read_at`). An answer with no stamp is taken as it is.
async fn read_at_least(
    node: &Node,
    service: &str,
    request: &host::Query,
    at_least: u32,
    why: &str,
    waits: Waits,
) -> Result<psibase_client_plugin::stamp::Stamped> {
    answer_at_least(service, at_least, why, waits, |block| {
        node.read(service, &request.content_type, request.body.clone(), block)
    })
    .await
}

/// [`read_at_least`], whichever way the node is asked (`read`, which is
/// given the block to ask for).
///
/// EVERY ASK NAMES THE BLOCK TO THE NODE (`Psibase-At-Least-Block`, as
/// the browser's host sends it: [`Node::read`]). A node that honours it
/// waits for the block itself and answers with it: then there is no
/// early answer, and nothing of what follows happens. What follows is
/// for the answer a node did not wait for, or waited for in vain.
///
/// AN ANSWER THE NODE STAMPS WITH A BLOCK BELOW `at_least` IS ASKED FOR
/// ONCE MORE, AND ON NO CLOCK. The node says its blocks on the event
/// socket: the answer waits until the socket has said a head of
/// `at_least` or later ([`Says`]; the driver opens the socket if there is
/// none, [`Msg::BlockAwaited`]), and then the node is asked once more.
///   - THAT ONE MORE ANSWER IS GIVEN AS IT IS, whatever block it is of.
///     Nothing asks a third time: the plugin's next read is a new ask.
///   - THE WAIT IS BOUNDED IN BLOCKS ([`BLOCKS_WAITED`]): an answer too
///     far below `at_least` waits for nothing, and one that waits is
///     given as it is when the socket has said that many blocks and none
///     was its own. Neither is asked for once more.
///   - WHILE THE SOCKET IS DOWN (it could not be opened, its connection
///     is gone, the node has no place for it) nothing says a block, so
///     nothing is waited for: the answer that came is given as it is, at
///     once.
///   - The block the answer was given with is told to the driver
///     ([`Msg::Judged`]), which says to the person what was given under
///     the block asked for.
async fn answer_at_least<Read, Answer>(
    service: &str,
    at_least: u32,
    why: &str,
    mut waits: Waits,
    read: Read,
) -> Result<psibase_client_plugin::stamp::Stamped>
where
    Read: Fn(u32) -> Answer,
    Answer: std::future::Future<Output = Result<psibase_client_plugin::stamp::Stamped>>,
{
    let mut answer = read(at_least).await?;
    if let Some(block) = under(&answer, at_least) {
        // What the socket had said when this answer came: the blocks it
        // says from here on are the ones counted.
        let heard = *waits.says.borrow();
        // The node's head as far as it is known here: the socket's word,
        // and where it has said none (on this connection, or there is
        // no socket yet) the answer's own block.
        let head = match heard.head {
            0 => block,
            head => head,
        };
        let near = at_least.saturating_sub(head) <= BLOCKS_WAITED;
        // (Said for whoever looks: a read made for a block was answered
        // as of an earlier one.)
        let then = match near {
            true => "asked once more when the node says that block",
            false => "too far to wait for, given as it is",
        };
        crate::dev_log(&format!("{service}: a read for block {at_least} ({why}) was answered as of block {block}, the node's head being block {head}: {then}"));
        if near {
            let _ = waits.tx.send(Msg::BlockAwaited);
            let last = heard.blocks + u64::from(BLOCKS_WAITED);
            let said = waits
                .says
                .wait_for(|says| says.down || says.head >= at_least || says.blocks >= last)
                .await
                .is_ok_and(|says| !says.down && says.head >= at_least);
            if said {
                answer = read(at_least).await?;
            }
        }
    }
    if at_least != 0 {
        let _ = waits.tx.send(Msg::Judged {
            app: waits.app,
            asked: at_least,
            answered: answer.block.as_ref().map(|block| block.number),
        });
    }
    Ok(answer)
}

/// What the event socket is asked for a plugin's subscription: the node
/// makes the query as a request to the service's host and sends its
/// answer, then the service's events. GraphQL text goes to `/graphql` (the
/// node's default content type); a pql request to `/pql` as the bytes it
/// is (`host::door`), and comes back as the pql answer's bytes. A query
/// that is fetched and not posted (the pql schema) is not a subscription.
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
            door.content_type.map(str::to_string),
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
            ("/graphql", None, b"query { clpsiTestNoSuchField }".to_vec());
    }
    Ok(events::Command::Subscribe {
        sub,
        service: app.to_string(),
        target: target.to_string(),
        query,
        content_type,
    })
}

/// A subscription is good once it has lived this long after its answer.
const PROVEN_AFTER: Duration = Duration::from_secs(2);

/// A question only clpsi asks: drawn by clpsi, answered to clpsi.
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
    /// `host.pick_files`: clpsi's own chooser of files ([`crate::files`]);
    /// handles to what was chosen go back to the plugin.
    Pick {
        call: u64,
        options: host::PickOptions,
    },
    /// `host.save_file`: the chooser, for where a file is kept.
    Save { call: u64, name: String },
    /// `host.outside` for a host that is not on the user's list: clpsi's
    /// own question. Yes is remembered and the request is made.
    Outside {
        call: u64,
        app: String,
        via: String,
        host: String,
        request: host::OutsideRequest,
    },
    /// clpsi's own question before it finishes transfers on another
    /// network as the person's account there ([`crate::across`]).
    Across { id: u64 },
    /// `host.background_ask` of an app the person was never asked about
    /// ([`crate::background`]): clpsi's own question. Allow and Not now
    /// are kept as the app's switch; closed with neither, nothing is.
    /// `waiting`: the plugin's calls it answers, each with the view's
    /// request it was made in (a second ask joins the question that is up).
    Background {
        app: String,
        reason: String,
        waiting: Vec<(u64, u64)>,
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
    /// It is answered in clpsi's chooser of files, which takes the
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
                waiting.first().map_or(0, |(call, _)| *call)
            }
        }
    }
    pub fn is_secret(&self) -> bool {
        matches!(self.kind, QuestionKind::Passphrase { .. })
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

/// What a subscription whose answer was of too early a block waits for
/// the event socket to say ([`Sub::waits_for`]).
#[derive(Debug, Clone, Copy)]
struct Awaited {
    /// Its block: when the socket says it, or a later one, the
    /// subscription is asked for once more.
    block: u32,
    /// How many heads below that block the socket may still say: with
    /// the last of them it is asked for once more all the same
    /// ([`BLOCKS_WAITED`]).
    heads: u32,
}

struct Sub {
    call: u64,
    app: String,
    /// What was asked, to ask it once more where its answer is of too
    /// early a block (the session's own last transaction,
    /// `--at-least-block`), and whether that was done.
    command: Option<events::Command>,
    asked_again: bool,
    /// What the event socket is to say before it is asked for that once
    /// more: its answer was of too early a block, and the node is not
    /// subscribed to meanwhile.
    waits_for: Option<Awaited>,
    /// The block its query was answered at, once it was.
    answered: Option<u32>,
    answered_at: Option<Instant>,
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
    /// until the terminal acts on them.
    pub presentations: VecDeque<Presentation>,
    pub dismissed: VecDeque<Presentation>,
    /// Apps whose client plugin was started again because it changed:
    /// until the terminal acts on it (each terminal starts its own view
    /// of the app again).
    pub restarted: VecDeque<String>,
    /// The network no longer takes this client's key for the signed-in
    /// account (it was replaced): until the terminal acts on it.
    pub key_replaced: bool,
    /// The plugins' events since this terminal last asked: for its notice.
    heard: Vec<psibase_broker::Outside>,
    /// WHAT THIS TERMINAL'S PERSON IS TOLD OF TRANSACTIONS SENT IN THE
    /// BACKGROUND ([`Driver::acted`]): one for each, the oldest first,
    /// until the terminal's screen takes them for its bars. (A terminal
    /// with no screen has each written to its error stream at once.)
    pub acted: VecDeque<crate::background::Told>,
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
    /// a locked key: `$CLPSI_PASSPHRASE` of the process that sits at the
    /// terminal. In a broker process it came with the terminal's hello and
    /// is kept for as long as that connection lasts; it is never written,
    /// never logged, and never used for another terminal's transaction.
    pub passphrase: Option<String>,
    /// The passphrases clpsi keeps for keys it took in from the browser
    /// ([`crate::keep`]): this process's own store where it sits at the
    /// terminal; in a broker process what THIS terminal lent in its hello
    /// (and on the sign-in screen's asking), held as `passphrase` is: in
    /// memory, for as long as that connection lasts; never written, never
    /// logged, and never tried for another terminal's transaction or on
    /// another terminal's sign-in screen. (Every terminal of this user on
    /// this home lends from the same store, so each has it of its own.)
    pub kept: crate::keep::Kept,
    /// Read no earlier than this block (`--at-least-block`): the node is
    /// told the block, and an answer of an earlier one is asked for once
    /// more, within a bound of blocks ([`answer_at_least`]).
    pub at_least: u32,
    /// Whether a view can be brought to the front here (a screen is
    /// open): otherwise a plugin's `present` is answered "not now".
    pub can_present: bool,
    /// Files the person NAMED on this terminal's command line
    /// (`clpsi <app> <command> <file>…`): chosen by the user as much as
    /// in the chooser, and what the next `host.pick_files` of this
    /// terminal's request answers, once. `given_save`: likewise `-o
    /// <file>` for the next `host.save_file`.
    pub given_files: Option<Vec<PathBuf>>,
    /// What an unattended run says of its own workings on the error
    /// stream goes to the developer's log only ([`crate::across`]: the
    /// person reads clpsi's own lines there).
    pub quiet: bool,
    pub given_save: Option<PathBuf>,
    /// Where this terminal's chooser of files opens: the directory the
    /// terminal's process was started in (none: this process's), and
    /// then the one a file was last chosen in.
    pub cwd: Option<PathBuf>,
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
    /// By app: how many of its subscriptions in a row came to nothing, and
    /// when the last did. See [`retry_after`].
    failed_subs: HashMap<String, (u32, Instant)>,
    /// The network no longer takes this client's key for the signed-in
    /// account (it was replaced): every terminal there is was told
    /// (`Terminal::key_replaced`), and one that comes later is.
    key_was_replaced: bool,
    /// Another interactive clpsi of this user on this home has the
    /// user's lock: this one is a second, separate view (a broker and
    /// plugin instances of its own), and its title bar says so.
    pub second_view: bool,
    /// The user's lock, held while this session lasts.
    broker_lock: Option<std::fs::File>,
    /// The home's session (who is signed in, with which token and key) as
    /// it was when this session began. None: this process does not look
    /// at it (nobody sits at it), or it found it changed.
    session_seen: Option<(Option<String>, Option<String>, Option<String>)>,
    /// ANOTHER PROCESS CHANGED THE HOME'S SESSION, as this one found when
    /// it looked ([`Driver::look_at_session`]): what the home says now,
    /// and how a terminal would go on, in words. It stays: nothing is
    /// signed for a session that is over. And whether the terminals were
    /// told of it ([`Driver::session_moved`]).
    session_over: Option<(String, String)>,
    session_over_said: bool,
    /// The last transaction of this session that was applied: its block
    /// where the node named it, and what this session reads from since.
    pub last_applied: Option<LastApplied>,
    /// The highest block the node told this client of on the event
    /// socket: see `push_after`.
    told_of: u32,
    /// FROM WHICH BLOCK ON EACH SERVICE THAT TELLS OF CHANGED SITES IS
    /// HEARD ([`crate::site_changed`], `events::Event::Heard`); a service
    /// that is not heard now has no entry. See `heard_from`.
    sites_heard: HashMap<AccountNumber, u32>,
    /// The block of the last change of its site that the node told, for
    /// each app whose client plugin runs here (`site_changed`).
    sites_changed: HashMap<String, u32>,
    /// The apps whose client plugin file is being asked for again
    /// (`entered`).
    asking: std::collections::HashSet<String>,
    /// How often the chain switched forks or the event connection was
    /// lost (`sites_of_another_branch`).
    forks: u64,
    /// The highest block the node told of on the event socket since then:
    /// an answer the node gives now is of that block at least.
    sites_seen: u32,
    /// For tests (`CLPSI_BREAK_QUERY=<service>:<n>`): the next `n`
    /// subscriptions of that service are sent with a query its service
    /// does not answer.
    break_queries: HashMap<String, u32>,
    /// For tests (`CLPSI_BREAK_QUERY=<service>:<n>:compiled`): the answer
    /// to such a query is still read with what the plugin's own query was
    /// compiled with, which cannot read it (as a service answers that has
    /// other definitions than the schema held).
    break_compiled: bool,
    pub connection: Connection,
    pub head: Option<Head>,
    /// What the event socket last said of the node's blocks, for the
    /// reads that wait for one ([`Says`], [`Driver::waits`]).
    says: tokio::sync::watch::Sender<Says>,
    /// THE APPS THAT WERE GIVEN AN ANSWER OF TOO EARLY A BLOCK, and have
    /// had none since that is of the block asked for ([`Driver::judged`]).
    pub behind: HashMap<String, Behind>,
    tables: HashMap<String, Tables>,
    /// The files the user chose, by app: what a plugin may read or write
    /// ([`crate::files`]). The session's: gone with it.
    grants: crate::files::Grants,
    /// Transactions that wait for the user, the passphrase or the tapos.
    /// Each with the terminal it is asked of: the one whose view asked for
    /// it ([`Driver::view_that_asked`]), or, for one no view asked for that
    /// is sent in the background ([`Driver::in_background`]), a terminal
    /// that has the app's view open. The last member says which: `Some`
    /// is one SENT IN THE BACKGROUND, for which nobody is asked anything,
    /// its key's passphrase included, and holds THE APP'S WORDS for it (what
    /// its plugin gave `submit_under`), which the person is told when it has
    /// been sent ([`Driver::acted`]).
    waiting: HashMap<
        u64,
        (
            Option<SeatId>,
            String,
            Vec<psibase::Action>,
            Vec<Evidence>,
            Option<String>,
        ),
    >,
    /// TRANSACTIONS SENT IN THE BACKGROUND WHOSE ANSWER IS NOT KNOWN YET:
    /// signed and handed to the node (`push`), by the broker's number of
    /// the call, each with the terminal it was signed for, its app, and the
    /// app's words. The person is told of each ONCE: when its answer comes
    /// (`Msg::Done`), or when this run ends first ([`Driver::run_ended`]).
    acting: HashMap<u64, (Option<SeatId>, String, String)>,
    /// Where a line for a person at a terminal WITH NO SCREEN goes (a
    /// command's run: `clpsi <app> <command>`, `call`, `session`): this
    /// process's error stream, behind `clpsi: `. A test has its own.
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
    /// clpsi with a broker of its own has one, 0, from the start (also
    /// `clpsi call`, which has no screen: its settings are kept there); a
    /// broker process has one per attached terminal and none between.
    terminals: HashMap<SeatId, Terminal>,
    /// What is read for a terminal that is not there: nothing.
    nobody: Terminal,
    /// Whether the last transaction's tapos came from the socket (true) or
    /// was fetched (false): for the curious, and for tests.
    pub tapos_from_socket: Option<bool>,
    /// A broker process: the views are run by this process OUTSIDE the
    /// broker, an instance per terminal ([`crate::views`]). None: a clpsi
    /// with a broker of its own, whose one terminal's views are the
    /// broker's members (`add_view`).
    views: Option<Views>,
    /// The apps whose plugin's events are also handed outside the broker.
    listened: std::collections::HashSet<String>,
    /// With a broker of its own: the apps whose VIEW THIS RUN STANDS IN
    /// FOR ([`Driver::stand_in`]): `clpsi <app> <command>`, `clpsi call`
    /// and `clpsi session` make the requests the app's view would, with no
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

impl Driver {
    /// For a clpsi that somebody sits at (`open`, not `call`): takes the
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
                    "another clpsi of {} has this home's lock: this is a second, separate view",
                    self.user
                ));
            }
        }
    }

    /// Notes the home's session as it is now, to notice when another
    /// process changes it ([`Driver::session_moved`]).
    pub fn note_session(&mut self) {
        let session = crate::config::Session::load(&self.home);
        self.session_seen = Some((session.user, session.token, session.key));
    }

    /// A terminal attaches (a broker process): from now on `seat` is one
    /// of this driver's terminals, with what its person gave beforehand.
    /// `kept`: what it lent of the passphrases clpsi keeps.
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
    fn view_that_asked(&self, call: &HostCall) -> std::result::Result<SeatId, String> {
        let none = || crate::background::NO_VIEW_ASKED.to_string();
        if call.root == 0 {
            return Err(none());
        }
        let Some(views) = &self.views else {
            return self.whose(call.root).ok_or_else(none);
        };
        match views.asked_by(call.root) {
            Some((seat, app)) if self.terminals.contains_key(&seat) => {
                if app != call.origin {
                    return Err(format!(
                        "a view of {app} asked, and the transaction is said to start at {}",
                        call.origin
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
    ///   - a clpsi with a broker of its own: its one terminal, 0, where the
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
    /// the broker's own fields of the call (no plugin can set any of them):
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
    ///   - `words` (the broker's `permission_of` the call): the plugin's
    ///     words for it, plain, at most `WORDS_MAX` characters;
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
    fn in_background(
        &self,
        call: &HostCall,
        actions: &[TxAction],
        evidence: bool,
        words: Option<&str>,
    ) -> std::result::Result<SeatId, String> {
        use crate::background::{switch_off, words_fault, Switches, NEEDS_FUEL, WORDS_MAX};
        let app = call.app.as_str();
        if call.confirm {
            return Err(format!("{app}'s plugin sent it with `submit`, which would have the person asked: in the background a plugin sends with `submit_under`, with words that say what it is"));
        }
        if !call.joined.is_empty() {
            return Err(
                "a transaction several apps' plugins built is not sent in the background"
                    .to_string(),
            );
        }
        if evidence {
            return Err("a transaction with evidence is not sent in the background".to_string());
        }
        if call.under.as_deref() != Some(app) {
            return Err(format!("it is not {app}'s own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under`"));
        }
        if call.from != app || call.origin != app {
            return Err(format!(
                "{} started this: in the background an app sends only what its own plugin started",
                call.origin
            ));
        }
        if call.fuel != 0 {
            return Err(NEEDS_FUEL.to_string());
        }
        if let Some(fault) = words_fault(words.unwrap_or_default(), WORDS_MAX) {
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
        if psibase_broker::broker::guarded(app) {
            return Err(format!("an action of {app} is sent from its own view with the person there, never in the background"));
        }
        if actions
            .iter()
            .any(|action| psibase_broker::broker::owner_of(&action.service) != app)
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
    /// plugin, or the request has ended. (A clpsi with a broker of its own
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
            .filter(|(call, root)| !self.asked_in_open(*call, *root))
            .map(|(call, _)| *call)
            .collect();
        if ended.is_empty() {
            return moved;
        }
        for terminal in self.terminals.values_mut() {
            terminal
                .questions
                .retain_mut(|question| match &mut question.kind {
                    QuestionKind::Background { waiting, .. } => {
                        waiting.retain(|(call, _)| !ended.contains(call));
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

    /// What the node made of the pushed transaction `id` is handed to the
    /// plugin that sent it.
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
    /// known: THE PERSON IS TOLD, in clpsi's own sentence
    /// ([`crate::background::Told`]: the app, applied or refused; and the
    /// app's words for it, set apart as the app's).
    ///   - WHO: the terminal it was signed for (the one whose open view of
    ///     the app let it through, `in_background`). That terminal gone
    ///     since: every terminal that is attached now. None is: nobody is
    ///     here to be told, and the developer's log has the line.
    ///   - WHERE: a terminal with a screen has it on its bars, in clpsi's
    ///     colour, until its person lets it go (`tui.rs` takes it from
    ///     `Terminal::acted`); a terminal with no screen (a command's run)
    ///     as one line on its error stream, at once.
    /// Called ONCE for a transaction: by `Msg::Done` for what `acting` held,
    /// or by [`Driver::run_ended`].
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

    /// THIS RUN IS OVER (a command's: `clpsi <app> <command>`, `call`,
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
    pub fn detach(&mut self, seat: SeatId) {
        while self.question(seat).is_some() {
            self.answer(seat, Answer::Gone);
        }
        if let Some(mut terminal) = self.terminals.remove(&seat) {
            // What it gave for its connection goes with it: no other
            // terminal, and no later one, has it.
            gone_with_the_terminal(&mut terminal.passphrase, &mut terminal.kept);
            for presentation in terminal.presentations {
                self.broker
                    .presentation_undecided(&presentation.app, &presentation.request);
            }
        }
        // Its views, where this process runs them, are over with it.
        if let Some(views) = self.views.as_mut() {
            views.end_seat(seat);
        }
        self.settle();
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
    ///
    /// `true`: another process changed the home's session since this one
    /// began. That is found once and stays ([`Driver::session_moved`]
    /// tells the terminals); the file is not read again after it.
    pub fn look_at_session(&mut self) -> bool {
        let Some(seen) = self.session_seen.as_ref() else {
            return self.session_over.is_some();
        };
        let session = crate::config::Session::load(&self.home);
        let now = (session.user, session.token, session.key);
        if now == *seen {
            return false;
        }
        let said = match (&now.0, &seen.0) {
            (None, _) => (
                "this home is now signed out (changed in another terminal)".to_string(),
                "signed out".to_string(),
            ),
            (Some(user), was) if Some(user) != was.as_ref() => (
                format!("this home is now signed in as {user} (changed in another terminal)"),
                format!("as {user}"),
            ),
            (Some(user), _) if now.2 != seen.2 => (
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

    pub fn new(
        apps: Apps,
        node: Node,
        home: Home,
        user: &str,
        chain: &str,
        key: Option<String>,
    ) -> Driver {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut broker = Broker::new(user, chain);
        let loader = apps.clone();
        broker.set_loader(Box::new(move |service| {
            Ok(Box::new(loader.plugin(service)?.start()?) as Box<dyn psibase_broker::ModuleIo>)
        }));
        // Who keeps a payer's fuel up: the network's resource app, unless
        // `$CLPSI_FUEL_APP` names another (empty: nobody is asked). Its
        // client plugin is asked before every transaction is signed.
        if !user.is_empty() {
            broker.set_fuel_app(
                &std::env::var("CLPSI_FUEL_APP").unwrap_or_else(|_| "vserver".to_string()),
            );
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
            key_was_replaced: false,
            second_view: false,
            broker_lock: None,
            session_seen: None,
            session_over: None,
            session_over_said: false,
            last_applied: None,
            told_of: 0,
            sites_heard: HashMap::new(),
            sites_changed: HashMap::new(),
            asking: std::collections::HashSet::new(),
            forks: 0,
            sites_seen: 0,
            break_queries: std::env::var("CLPSI_BREAK_QUERY")
                .ok()
                .and_then(|text| {
                    let mut parts = text.split(':');
                    Some((parts.next()?.to_string(), parts.next()?.parse().ok()?))
                })
                .into_iter()
                .collect(),
            break_compiled: std::env::var("CLPSI_BREAK_QUERY")
                .map_or(false, |text| text.ends_with(":compiled")),
            // Nothing is subscribed to yet: the event socket says
            // `Connecting` itself when the first subscription opens it.
            connection: Connection::Quiet,
            head: None,
            says: tokio::sync::watch::channel(Says::default()).0,
            behind: HashMap::new(),
            tables: HashMap::new(),
            grants: crate::files::Grants::default(),
            waiting: HashMap::new(),
            acting: HashMap::new(),
            to_error_stream: Box::new(|line| eprintln!("clpsi: {line}")),
            names: names::Directory::new(),
            naming: HashMap::new(),
            question_since: None,
            paused_ms: 0,
            ahead_ms: 0,
            // This process's own terminal (or, for `clpsi call`, what its
            // command line gave): a broker process has none until one attaches.
            terminals: HashMap::from([(
                0,
                Terminal {
                    passphrase: std::env::var("CLPSI_PASSPHRASE").ok(),
                    ..Terminal::default()
                },
            )]),
            nobody: Terminal::default(),
            tapos_from_socket: None,
            views: None,
            listened: std::collections::HashSet::new(),
            stands_in: std::collections::HashSet::new(),
            plugin_wakes: HashMap::new(),
            plugin_wake_turn: 0,
        }
    }

    // -----------------------------------------------------------------
    // Views: the broker's members (a clpsi of its own), or run by this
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
        match self.views.as_mut() {
            Some(views) => views.notify(seat, app, method, body),
            None => self.broker.notify(
                &psibase_client_plugin::envelope::view_address(app),
                method,
                body,
            ),
        }
    }

    /// What came out of the broker for somebody outside it since `seat`
    /// last asked: the plugins' events (a terminal shows a notice of an
    /// app in the background). Every terminal hears every event.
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
        // (Nobody's replies are dropped; events are every terminal's to hear.)
        for message in rest
            .into_iter()
            .filter(|message| message.in_reply_to.is_none())
        {
            for terminal in self.terminals.values_mut() {
                terminal.heard.push(message.clone());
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
    /// `clpsi login` does, and the token is thrown away. The key must be
    /// unlocked. The failure is the node's word, put plainly: there is no
    /// such account, or the key is not that account's.
    pub async fn try_sign_in(&mut self, account: &str, key: &str) -> Result<()> {
        // An account's NAME, as at `clpsi login`: never a number's text.
        let user = account
            .parse::<psibase::AccountName>()
            .map(|name| name.number())
            .map_err(|_| anyhow!("`{account}` is not an account name"))?;
        let mut node = self.node.clone();
        node.token = None;
        // The signature is released by the broker of the user who signs in.
        let mut broker = Broker::new(account, &self.chain);
        let vault = &self.vault;
        let attempt = node
            .login(user, |transaction| {
                let (packed, digest) = vault.prepare(key, transaction)?;
                let call = broker
                    .sign_in(digest.to_vec())
                    .map_err(|why| anyhow!("{why}"))?;
                Ok(VaultClient::assemble(
                    packed,
                    vault.sign_digest(key, &call.digest)?,
                ))
            })
            .await;
        attempt
            .map(|_| ())
            .map_err(|error| crate::signin::plainly(account, &format!("{error:#}")))
    }

    /// Asks the node, once, whether it still takes this client's key for
    /// the signed-in account: a sign-in that is not kept (the same trial
    /// the sign-in screen makes). So that a session whose key was replaced
    /// says so when it OPENS, not at the user's first transaction. Only
    /// where the key is unlocked already: nobody is asked a passphrase
    /// for a check. The answer comes as a message.
    pub fn check_key(&mut self) {
        let (Some(key), false) = (self.key.clone(), self.user.is_empty()) else {
            return;
        };
        if !self.vault.is_unlocked(&key) {
            return;
        }
        let Ok(user) = AccountNumber::from_exact(&self.user) else {
            return;
        };
        let (mut node, vault, tx, account, chain) = (
            self.node.clone(),
            self.vault.clone(),
            self.tx.clone(),
            self.user.clone(),
            self.chain.clone(),
        );
        node.token = None;
        // (On a thread of its own: a broker is not sent between threads.)
        std::thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            let mut broker = Broker::new(&account, &chain);
            let attempt = runtime.block_on(node.login(user, |transaction| {
                let (packed, digest) = vault.prepare(&key, transaction)?;
                let call = broker
                    .sign_in(digest.to_vec())
                    .map_err(|why| anyhow!("{why}"))?;
                Ok(VaultClient::assemble(
                    packed,
                    vault.sign_digest(&key, &call.digest)?,
                ))
            }));
            // Only a refusal of the sign-in itself says the key is not the
            // account's; a node that cannot be reached says nothing.
            let refused = attempt.as_ref().err().map_or(false, |error| {
                format!("{error:#}").contains(crate::node::KEY_REFUSED)
            });
            let _ = tx.send(Msg::KeyChecked(!refused));
        });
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
    /// that come up.
    pub fn settle(&mut self) {
        loop {
            self.broker.set_now(self.now());
            let calls = self.broker.pump();
            let mut moved = !calls.is_empty();
            for call in calls {
                self.host_call(call);
            }
            moved |= self.carry_views();
            moved |= self.background_over();
            if !moved {
                break;
            }
        }
        for line in std::mem::take(&mut self.broker.log) {
            crate::dev_log(&line);
        }
    }

    /// Waits for the next thing from outside (the network, the socket, a
    /// timeout), at most `limit`, and handles it. `false`: the time passed.
    pub async fn step(&mut self, limit: Duration) -> bool {
        self.settle();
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
        let got = tokio::time::timeout(wait, self.rx.recv()).await;
        let handled = match got {
            Ok(Some(msg)) => {
                self.handle(msg);
                // Whatever else is already there.
                while let Ok(msg) = self.rx.try_recv() {
                    self.handle(msg);
                }
                true
            }
            _ => false,
        };
        self.tick();
        self.settle();
        handled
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
            Msg::Done { id, result } => {
                // ONE SENT IN THE BACKGROUND: its answer is known now (or
                // that none will come), and THE PERSON IS TOLD, once.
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
                self.done(id, result)
            }
            // The node's answer to a plugin's `account_names` or
            // `account_of`. (None waits: the answer of a lookup that is
            // over, which nobody is told.)
            Msg::Names { id, said } => {
                if let Some(naming) = self.naming.remove(&id) {
                    let result = said.and_then(|said| self.named(naming, &said));
                    self.handle(Msg::Done { id, result });
                }
            }
            Msg::AppliedAt(applied) => self.last_applied = Some(applied),
            Msg::Across(event) => crate::across::event(self, event),
            Msg::KeyChecked(still_this_accounts) => {
                if !still_this_accounts {
                    self.key_replaced();
                }
            }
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
                    // (The broker's own type for the same number: it cannot name `psibase`'s.)
                    let list = list
                        .iter()
                        .map(|account| names::AccountNumber::new(account.value))
                        .collect();
                    self.broker.set_allowed_verifiers(&app, list);
                }
                Err(error) => {
                    // Not known: what waited is refused (an empty list),
                    // and the chain is asked again the next time.
                    let said = format!("{app}: which verify services are its own could not be read ({error:#}): evidence is refused");
                    crate::dev_log(&said);
                    // (Said where a person sees it: the plugin is told only that the verify service is not the app's.)
                    eprintln!("clpsi: {said}");
                    self.broker.set_allowed_verifiers(&app, Vec::new());
                    self.broker.forget_allowed_verifiers(&app);
                }
            },
            Msg::Tapos { id, result } => match result {
                Ok(tapos) => self.push(id, tapos),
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
            Msg::Asked {
                app,
                seen,
                forks,
                answer,
            } => self.asked(&app, seen, forks, answer),
            Msg::DoorKnown(call) => self.host_call(call),
            // ONE SOCKET FOR THE DRIVER, opened by whoever needs it first
            // (a subscription, or this) and left open as a subscription's
            // is: not one for each read that waits.
            Msg::BlockAwaited => {
                self.events_socket();
            }
            Msg::Judged {
                app,
                asked,
                answered,
            } => self.judged(app, asked, answered),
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
                    let _ = self.events_socket().send(command);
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
                    // A subscription that waits for the socket to say a
                    // block is over as every other is when the connection
                    // goes (the socket itself knows of none to end: it is
                    // not subscribed to meanwhile): with the reason, and
                    // its plugin asks again.
                    let waited: Vec<u32> = self
                        .subs
                        .iter()
                        .filter(|(_, sub)| sub.waits_for.is_some())
                        .map(|(sub, _)| *sub)
                        .collect();
                    for sub in waited {
                        if let Some(entry) = self.subs.remove(&sub) {
                            self.broker.host_fail(entry.call, why);
                        }
                    }
                }
                // For the reads that wait for a block: a connection has
                // said none yet, and one that is down will say none (a
                // read does not wait for it).
                let blocks = self.says.borrow().blocks;
                self.says.send_replace(Says {
                    head: 0,
                    down: matches!(state, Connection::Reconnecting(_) | Connection::NotLive(_)),
                    blocks,
                });
                if state != Connection::Live {
                    self.head = None;
                    // What the node said on a socket that is gone is not
                    // what it will say on the next (a reset: another
                    // branch): the next answers say where it is.
                    self.told_of = 0;
                    // And an account's row may not be there on another
                    // branch: the spellings are read again, for every app.
                    self.names.forget();
                    // What the node tells of changed sites from here on is
                    // not heard, until a connection says from which block
                    // it is; and the next connection may be to another
                    // branch.
                    self.sites_heard.clear();
                    self.sites_of_another_branch();
                }
                self.connection = state;
            }
            events::Event::Heard { service, from } => match from {
                Some(block) => {
                    self.sites_seen = self.sites_seen.max(block);
                    self.sites_heard.insert(service, block);
                }
                None => {
                    self.sites_heard.remove(&service);
                }
            },
            events::Event::Listened { block, body } => {
                self.sites_seen = self.sites_seen.max(block);
                self.site_changed(block, &body);
            }
            events::Event::Reset => self.sites_of_another_branch(),
            events::Event::Head(head) => {
                self.told_of = self.told_of.max(head.block);
                self.sites_seen = self.sites_seen.max(head.block);
                self.head = Some(head);
                let blocks = self.says.borrow().blocks + 1;
                self.says.send_replace(Says {
                    head: head.block,
                    down: false,
                    blocks,
                });
                // A subscription that waits for this block (its answer was
                // of an earlier one) is asked for once more. So is one
                // that the socket has now said [`BLOCKS_WAITED`] heads to
                // and none was its block: the one more answer is its own
                // whatever block it is of, and it waits no longer on a
                // node that lags.
                let due: Vec<events::Command> = self
                    .subs
                    .values_mut()
                    .filter_map(|sub| {
                        let awaited = sub.waits_for.as_mut()?;
                        awaited.heads = awaited.heads.saturating_sub(1);
                        if head.block < awaited.block && awaited.heads != 0 {
                            return None;
                        }
                        sub.waits_for = None;
                        sub.command.clone()
                    })
                    .collect();
                for command in due {
                    self.handle(Msg::Subscribe(command));
                }
                // A subscription that has lived a while is a good one.
                let proven: Vec<String> = self
                    .subs
                    .values()
                    .filter(|s| {
                        s.answered_at
                            .map_or(false, |at| at.elapsed() >= PROVEN_AFTER)
                    })
                    .map(|s| s.app.clone())
                    .collect();
                for app in proven {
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
            } => {
                if status == 200 {
                    self.told_of = self.told_of.max(block);
                }
                let applied = self.floor(None);
                let Some(entry) = self.subs.get_mut(&sub) else {
                    return;
                };
                let floor = applied.max(entry.at_least);
                let call = entry.call;
                if status != 200 {
                    let app = entry.app.clone();
                    self.subs.remove(&sub);
                    if let Some(socket) = &self.socket {
                        let _ = socket.send(events::Command::Unsubscribe { sub });
                    }
                    let text = crate::node::query_refused_words(status, &body);
                    self.sub_failed(&app);
                    self.broker.host_fail(
                        call,
                        &failure(
                            kind::REFUSED,
                            format!("the node refused the query ({status}): {text}"),
                        ),
                    );
                    return;
                }
                // OF TOO EARLY A BLOCK (the session's own last transaction,
                // `--at-least-block`): asked for ONCE more, and on no
                // clock: when the socket has said a head of that block
                // (`Head`, above). Until then the plugin's call stays open
                // and nothing of this answer is given. The one more answer
                // is the subscription's whatever block it is of: the node
                // sends what comes after it, so what the plugin holds
                // moves on with the chain by itself.
                // THE WAIT IS BOUNDED IN BLOCKS, as a read's is
                // ([`BLOCKS_WAITED`]): an answer too far below its block
                // (by the socket's head; where it has said none, by the
                // answer's own block) waits for nothing and is given as
                // it is; and one that waits is asked for once more when
                // the socket has said that many heads (`Head`, above).
                let head = self.head.map_or(block, |head| head.block);
                let near = floor.saturating_sub(head) <= BLOCKS_WAITED;
                if block < floor && !entry.asked_again && near {
                    if let Some(command) = entry.command.clone() {
                        entry.asked_again = true;
                        if let Some(socket) = &self.socket {
                            let _ = socket.send(events::Command::Unsubscribe { sub });
                        }
                        crate::dev_log(&format!("{}: a subscription for block {floor} was answered as of block {block}: asked once more when the node says that block", entry.app));
                        match self.head.is_some_and(|head| head.block >= floor) {
                            // (It said that block already: at once.)
                            true => {
                                let _ = self.tx.send(Msg::Subscribe(command));
                            }
                            false => {
                                entry.waits_for = Some(Awaited {
                                    block: floor,
                                    heads: BLOCKS_WAITED,
                                })
                            }
                        }
                        return;
                    }
                }
                if block < floor {
                    let how = match entry.asked_again {
                        true => "once more",
                        false => "too far below it to wait",
                    };
                    crate::dev_log(&format!("{}: its subscription for block {floor} was answered as of block {block}, {how}: given as it is", entry.app));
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
                        // IT CAME TO NOTHING, as a refusal does: the plugin's
                        // next subscription is held back on the host's
                        // schedule (3 s, then twice as long), so a service
                        // that goes on answering what cannot be read is not
                        // asked as fast as its plugin asks again.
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
                entry.answered_at = Some(Instant::now());
                entry.told = block;
                let update = host::Update {
                    block,
                    // As the service gave it, or as it was read above.
                    answer: Some(body),
                    events: vec![],
                };
                self.broker.host_reply(call, NEXT, psio::to_pssz(&update));
            }
            events::Event::Events { sub, block, bodies } => {
                self.told_of = self.told_of.max(block);
                if let Some(entry) = self.subs.get_mut(&sub).filter(|s| s.answered.is_some()) {
                    if entry
                        .answered_at
                        .map_or(false, |at| at.elapsed() >= PROVEN_AFTER)
                    {
                        self.failed_subs.remove(&entry.app);
                    }
                    // (A notice with nothing in it, of a block already told of, is not said again.)
                    if !entry.tells_of(block, bodies.len()) {
                        return;
                    }
                    let update = host::Update {
                        block,
                        answer: None,
                        events: bodies,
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
        let id = call.id;
        if let Err(error) = self.plugin_call(call) {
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

    fn plugin_call(&mut self, call: HostCall) -> Result<()> {
        let bad = |e: psio::pssz::PsszError| anyhow!("{}: bad arguments: {e}", call.method);
        let id = call.id;
        match call.method.as_str() {
            "query" => {
                let a: args::query = psio::from_pssz(&call.body).map_err(bad)?;
                let (node, tx, service, at_least, waits) = (
                    self.node.clone(),
                    self.tx.clone(),
                    call.app.clone(),
                    self.floor(self.whose(call.root)),
                    self.waits(&call.app),
                );
                tokio::spawn(async move {
                    let result = read_at_least(
                        &node,
                        &service,
                        &a.request,
                        at_least,
                        "the session's own last transaction, or --at-least-block",
                        waits,
                    )
                    .await
                    .map(|answer| psio::to_pssz(&answer.body));
                    let _ = tx.send(Msg::Done { id, result });
                });
            }
            // The same with the block the answer was read at.
            "read" => {
                let a: args::read = psio::from_pssz(&call.body).map_err(bad)?;
                let (node, tx, service, at_least, waits) = (
                    self.node.clone(),
                    self.tx.clone(),
                    call.app.clone(),
                    self.floor(self.whose(call.root)),
                    self.waits(&call.app),
                );
                tokio::spawn(async move {
                    let result = read_at_least(
                        &node,
                        &service,
                        &a.request,
                        at_least,
                        "the session's own last transaction, or --at-least-block",
                        waits,
                    )
                    .await
                    .map(|answer| psio::to_pssz(&answer));
                    let _ = tx.send(Msg::Done { id, result });
                });
            }
            // A read of a block or later: asked once more, when the node
            // says that block, where its answer is of an earlier one.
            "read_at" => {
                let a: args::read_at = psio::from_pssz(&call.body).map_err(bad)?;
                let floor = self.floor(self.whose(call.root));
                let (node, tx, service, at_least, waits) = (
                    self.node.clone(),
                    self.tx.clone(),
                    call.app.clone(),
                    a.at_least.max(floor),
                    self.waits(&call.app),
                );
                // Which asked for the block: the plugin (an event or a
                // write of that block), or this session's own floor.
                let why = if a.at_least >= floor {
                    "the plugin asked: an event or a write of that block"
                } else {
                    "the session's own last transaction"
                };
                tokio::spawn(async move {
                    let result = read_at_least(&node, &service, &a.request, at_least, why, waits)
                        .await
                        .map(|answer| psio::to_pssz(&answer));
                    let _ = tx.send(Msg::Done { id, result });
                });
            }
            "subscribe" => {
                let a: args::subscribe = psio::from_pssz(&call.body).map_err(bad)?;
                if a.request.content_type == host::GRAPHQL
                    && self.node.doors.known(&call.app).is_none()
                {
                    // How the service takes a query is not known yet: it
                    // is asked (once a session), and the call made then.
                    let (node, tx, call) = (self.node.clone(), self.tx.clone(), call.clone());
                    tokio::spawn(async move {
                        let _ = match node.door(&call.app).await {
                            Ok(_) => tx.send(Msg::DoorKnown(call)),
                            Err(error) => tx.send(Msg::Done {
                                id,
                                result: Err(error),
                            }),
                        };
                    });
                    return Ok(());
                }
                self.next_sub += 1;
                let sub = self.next_sub;
                if a.request.content_type == host::HEAD {
                    // The chain's head, which is on the socket for
                    // everybody: nothing is asked of the node for it.
                    self.events_socket();
                    let block = self.head.map_or(0, |head| head.block);
                    self.subs.insert(
                        sub,
                        Sub {
                            call: id,
                            app: call.app.clone(),
                            answered: Some(block),
                            answered_at: Some(Instant::now()),
                            command: None,
                            asked_again: false,
                            waits_for: None,
                            at_least: 0,
                            told: block,
                            compiled: None,
                        },
                    );
                    let update = host::Update {
                        block,
                        answer: Some(Vec::new()),
                        events: vec![],
                    };
                    self.broker.host_reply(id, NEXT, psio::to_pssz(&update));
                    return Ok(());
                }
                if self.user.is_empty() && self.node.token.is_some() {
                    // Nobody is signed in and the node knows this client as
                    // a guest: such a node tells a guest of blocks and
                    // nothing more, and CLOSES the socket of one that asks
                    // a service's query (for every app on it). So the
                    // query is not sent: it fails here, as not signed in,
                    // on the schedule of a subscription that came to
                    // nothing (a plugin that asks again at once does not spin).
                    self.sub_failed(&call.app);
                    let wait = retry_after(self.failed_subs.get(&call.app).map_or(1, |(n, _)| *n));
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(wait).await;
                        let why = failure(
                            kind::NOT_SIGNED_IN,
                            "sign in to follow this live: the network tells a guest of blocks only",
                        );
                        let _ = tx.send(Msg::Done {
                            id,
                            result: Err(anyhow!("{why}")),
                        });
                    });
                    return Ok(());
                }
                // GraphQL text for a service that takes pql is compiled
                // here, as for a read; the answer is read with it when it comes.
                let (request, compiled) = match self.node.doors.known(&call.app) {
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
                        answered_at: None,
                        command: None,
                        asked_again: false,
                        waits_for: None,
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
                // An app whose last subscriptions came to nothing is asked
                // for again on a schedule, not as fast as its plugin asks.
                let wait = match self.failed_subs.get(&call.app) {
                    Some((failures, when)) => retry_after(*failures).saturating_sub(when.elapsed()),
                    None => Duration::ZERO,
                };
                if wait.is_zero() {
                    self.events_socket()
                        .send(command)
                        .map_err(|_| anyhow!("the event socket is gone"))?;
                } else {
                    crate::dev_log(&format!(
                        "{}: its subscription is asked for again in {} ms",
                        call.app,
                        wait.as_millis()
                    ));
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(wait).await;
                        let _ = tx.send(Msg::Subscribe(command));
                    });
                }
            }
            // From the broker: a subscription its plugin let go of.
            psibase_broker::broker::CANCELLED => {
                let found = self
                    .subs
                    .iter()
                    .find(|(_, s)| s.call == id)
                    .map(|(sub, _)| *sub);
                if let Some(sub) = found {
                    let entry = self.subs.remove(&sub).unwrap();
                    // Let go of before it lived: it was of no use to the
                    // plugin (an answer it could not read).
                    if entry
                        .answered_at
                        .map_or(true, |at| at.elapsed() < PROVEN_AFTER)
                    {
                        self.sub_failed(&entry.app);
                    }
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
                let Some(seat) = seat else {
                    // Nobody is there to be shown it. The request is on
                    // the plugin's record; the user decides it in that app
                    // whenever they open it. (Never shown: a caller that
                    // was parked for it already is answered with the
                    // plugin's refusal as it was; nothing is delivered to
                    // the plugin a second time.)
                    self.broker
                        .presentation_undecided(&presentation.app, &presentation.request);
                    return Err(anyhow!(
                        "{}",
                        psibase_client_plugin::Error::needs_user(
                            &presentation.app,
                            &presentation.request,
                            "no view can be shown now"
                        )
                    ));
                };
                self.terminal(seat).presentations.push_back(presentation);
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
                // Every terminal looks whether it is the one it shows.
                for terminal in self.terminals.values_mut() {
                    terminal.dismissed.push_back(presentation.clone());
                }
            }
            // From the broker: one transaction, its actions stamped with
            // the service of the plugin that added each.
            psibase_broker::broker::SUBMIT => {
                let a: Submit = psio::from_pssz(&call.body).map_err(bad)?;
                self.submit(
                    call,
                    a.actions,
                    a.evidence.unwrap_or_default(),
                    a.evidence_by.unwrap_or_default(),
                )?;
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
            // asked: clpsi's own question at the terminal whose view asked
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
                // The question is up already: this call waits for the same answer.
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
                            waiting.push((id, call.root));
                            return Ok(());
                        }
                    }
                }
                self.ask(
                    Some(seat),
                    // THE QUESTION IS CLPSI'S OWN: its fixed sentences, and
                    // the app's reason set apart as what the app says
                    // (`question_lines`). Nothing of the reason words what
                    // is approved: clpsi cannot check it against what the
                    // plugin sends later.
                    Question {
                        app: app.clone(),
                        title: NAME.to_string(),
                        lines: question_lines(&app, &a.reason),
                        kind: QuestionKind::Background {
                            app,
                            reason: a.reason,
                            waiting: vec![(id, call.root)],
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
                    // A script's (`clpsi call` without `--yes`).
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
                    let naming = Naming {
                        app: call.app.clone(),
                        numbers: asked.unknown().to_vec(),
                        at_least: self.floor(self.whose(call.root)),
                        what: NamingOf::Names(asked),
                    };
                    self.read_names(id, naming);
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
                        let naming = Naming {
                            app: call.app.clone(),
                            numbers: vec![number],
                            at_least: self.floor(self.whose(call.root)),
                            what: NamingOf::Spelling(a.spelling),
                        };
                        self.read_names(id, naming);
                    }
                }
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
                let a: args::table_get = psio::from_pssz(&call.body).map_err(bad)?;
                let row = self.tables_of(&call.app).store.get(&a.table, &a.key);
                self.broker.host_reply(id, OK, psio::to_pssz(&row));
            }
            "table_range" => {
                let a: args::table_range = psio::from_pssz(&call.body).map_err(bad)?;
                let page = self
                    .tables_of(&call.app)
                    .store
                    .range(&a.table, &a.page)
                    .map_err(|e| anyhow!("{e}"))?;
                self.broker.host_reply(id, OK, psio::to_pssz(&page));
            }
            "table_apply" => {
                let a: args::table_apply = psio::from_pssz(&call.body).map_err(bad)?;
                // Another clpsi of the same user may write the same file:
                // a group of writes is applied to what the file holds NOW,
                // under a lock, so a conditional write sees the other's.
                let path = self.tables_of(&call.app).path.clone();
                let lock = lock_file(&path)?;
                let tables = self.tables_of(&call.app);
                let applied = tables.store.apply(&a.writes);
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
            //   - not on the list: the user is asked HERE, in clpsi's own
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
            // clpsi's, shown at the terminal whose view's request led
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

    /// Asks the Accounts service for the stored spellings `naming` waits
    /// for: one request, as the signed-in user, whose answer comes as
    /// [`Msg::Names`] for the host call `id`. The query's text goes to the
    /// service as it is ([`Node::read_text_as_is`]): what the session
    /// knows of services' doors, which all apps share, is neither used nor
    /// added to, so the request is the same whichever app it is for.
    fn read_names(&mut self, id: u64, naming: Naming) {
        let (node, tx) = (self.node.clone(), self.tx.clone());
        let (query, at_least) = (names::names_query(&naming.numbers), naming.at_least);
        let waits = self.waits(&naming.app);
        self.naming.insert(id, naming);
        tokio::spawn(async move {
            let said = answer_at_least(
                names::ACCOUNTS,
                at_least,
                "the session's own last transaction, or --at-least-block",
                waits,
                |block| node.read_text_as_is(names::ACCOUNTS, &query, block),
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

    /// `app`'s client plugin is another file on the network, and a plugin
    /// was started from it (`started`): a new instance, which takes the
    /// place of the one that runs. It gets its `login` and rebuilds what
    /// it holds from the node (linear memory is a cache; its persistent
    /// tables are the host's and stay). What the old instance was asked
    /// fails with `instance-ended`; what it had asked for is forgotten,
    /// and its subscriptions are ended at the node. Every terminal is
    /// told, and starts its view of the app again so that it reads
    /// everything anew (the view's file is fetched again there, so a new
    /// view comes with a new plugin). One that did not start changes
    /// nothing: what runs keeps running.
    fn plugin_started_again(&mut self, app: &str, started: Result<crate::wasm::Running>) {
        // Another module: what the chain says of the app's package is read again.
        self.broker.forget_allowed_verifiers(app);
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
                    terminal.restarted.push_back(app.to_string());
                }
            }
            // What runs keeps running; the next view that is entered asks.
            Err(error) => crate::dev_log(&format!(
                "{app}: its client plugin changed, and the new one does not start: {error:#}"
            )),
        }
    }

    // -----------------------------------------------------------------
    // A plugin that was upgraded on the network (issue 2717). This is the
    // browser host's `packages/user/Supervisor/ui/src/host/host.ts`
    // (`siteChanged`, `mayHaveChanged`, `fresh`, `askAgain`), for a terminal.

    /// WHAT THE TERMINAL ITSELF LISTENS FOR on its event socket: that an
    /// account's site changed ([`crate::site_changed`]). Only with an
    /// account's session: the node tells a guest of blocks only, and
    /// closes the socket of one that asks for more.
    fn own_listeners(&self) -> Vec<events::Listener> {
        match self.node.has_session() && !self.user.is_empty() {
            true => crate::site_changed::LISTENERS.to_vec(),
            false => Vec::new(),
        }
    }

    /// THE CHAIN SWITCHED FORKS, or the connection the node spoke on is
    /// gone: the block each app's file was known to be of, and what was
    /// told of its site, were of a branch that may not be the chain's any
    /// more. Nothing is known of any file then, so each is asked for when
    /// a view is next entered (`may_have_changed`); and an answer that
    /// was asked for before settles nothing (`asked`).
    fn sites_of_another_branch(&mut self) {
        self.forks += 1;
        self.sites_seen = 0;
        self.apps.forget_blocks();
        self.sites_changed.clear();
    }

    /// FROM WHICH BLOCK ON THIS TERMINAL HEARS OF CHANGED SITES: what the
    /// node tells of a later block reaches it. None: it hears of none now
    /// (it has no event connection, which a terminal has once a plugin
    /// subscribed; or that has not spoken yet; or it dropped; or the node
    /// stopped sending for one of the services). IT HEARS ONLY WHILE EVERY
    /// SERVICE THAT TELLS OF THEM IS HEARD: an app's plugin is served by
    /// either store, and what one of them could not tell is not assumed
    /// because the other is heard.
    fn heard_from(&self) -> Option<u32> {
        let mut from = 0;
        for listener in &crate::site_changed::LISTENERS {
            from = from.max(*self.sites_heard.get(&listener.service)?);
        }
        Some(from)
    }

    /// The block an answer about `app`'s plugin file must be of, at
    /// least, for everything the node told (or could not tell this
    /// terminal) to be in it.
    fn need(&self, app: &str) -> u32 {
        let told = self.sites_changed.get(app).copied().unwrap_or(0);
        self.heard_from().unwrap_or(0).max(told)
    }

    /// WHETHER THE NODE MAY GIVE ANOTHER FILE for `app`'s client plugin
    /// than the one that runs here. It may where the node TOLD that the
    /// app's site changed in a block after the one the file is known to
    /// be of. And WHAT THIS TERMINAL COULD NOT HEAR IT DOES NOT ASSUME: it
    /// may while the terminal hears of no changed site at all
    /// (`heard_from`), and for a file of a block before the one the
    /// terminal hears from. A file of a `--dev` directory always may:
    /// nothing tells of a file on disk. Not for an app no plugin of which
    /// was started here.
    fn may_have_changed(&self, app: &str) -> bool {
        if !self.broker.has(app) {
            return false;
        }
        let Some(running) = self.apps.running(app) else {
            return false;
        };
        self.apps.dev.contains_key(app)
            || self.heard_from().is_none()
            || running.as_of < self.need(app)
    }

    /// THE NODE TOLD OF A CHANGED SITE ([`crate::site_changed`]). FOR AN
    /// APP WHOSE PLUGIN DOES NOT RUN HERE, NOTHING: the event is read and
    /// nothing is kept (every terminal that listens is told of every such
    /// change on the network, and anybody can cause one by writing to
    /// their own site). For one that runs, nothing is fetched and nothing
    /// is started again either: the block is noted, so that the app's
    /// file is asked for again when a view is next opened or entered
    /// (`entered`).
    fn site_changed(&mut self, block: u32, body: &[u8]) {
        let Some(account) = crate::site_changed::plugin_may_have_changed(body) else {
            return;
        };
        let runs = |app: &String| AccountNumber::from_exact(app).ok() == Some(account);
        let Some(app) = self.apps.with_plugin().into_iter().find(runs) else {
            return;
        };
        if !self.broker.has(&app) {
            return;
        }
        let told = self.sites_changed.entry(app).or_insert(0);
        *told = (*told).max(block);
    }

    /// Whether a view of `app` is open on a terminal (or this run stands
    /// in for one).
    fn has_view(&self, app: &str) -> bool {
        self.stands_in.contains(app)
            || self
                .terminals
                .values()
                .any(|terminal| terminal.open_apps.iter().any(|open| open == app))
    }

    /// A VIEW OF `app` IS OPENED OR ENTERED on a terminal
    /// (`tui::App::open`): THE ONLY MOMENT A PLUGIN IS ASKED FOR AGAIN.
    /// Never because an event came, and never on a clock. Where the node
    /// may give another file than the one that runs (`may_have_changed`),
    /// the file is asked for, once and conditionally (`Apps::plugin_again`,
    /// with the block the answer must be of: `need`):
    ///   - for THE APP ITSELF;
    ///   - for every app whose plugin runs here WITH NO VIEW OF ITS OWN on
    ///     any terminal: one that another app's plugin addressed, the fuel
    ///     app's. It has no view that could be entered, so any view's
    ///     entry is its moment. A plugin that has a view is left to that
    ///     view's entry.
    /// The terminal does not wait for the node: the request is made on a
    /// thread of its own and its answer comes as a message (`asked`). A
    /// file that is being asked for is not asked for again meanwhile.
    pub fn entered(&mut self, app: &str) {
        let mut apps = vec![app.to_string()];
        let others = self.apps.with_plugin().into_iter();
        apps.extend(others.filter(|other| other != app && !self.has_view(other)));
        for app in apps {
            if !self.may_have_changed(&app) || !self.asking.insert(app.clone()) {
                continue;
            }
            let (loader, tx) = (self.apps.clone(), self.tx.clone());
            let (need, seen, forks) = (self.need(&app), self.sites_seen, self.forks);
            std::thread::spawn(move || {
                let answer = loader.plugin_again(&app, need);
                let _ = tx.send(Msg::Asked {
                    app,
                    seen,
                    forks,
                    answer,
                });
            });
        }
    }

    /// THE NODE ANSWERED about `app`'s client plugin file (`entered`), or
    /// could not be asked:
    ///   - THE SAME FILE: nothing is started again and nothing a plugin
    ///     holds is touched; the file is only known to be of a later block
    ///     now, and under the tag the answer names (the same bytes may
    ///     have come under a new one: that one is sent from now on). (A
    ///     "not modified" comes without a block: it counts as of the block
    ///     the node had told of when it was asked, `seen`. An answer asked
    ///     for before a fork switch settles nothing: the next view that is
    ///     entered asks.)
    ///   - ANOTHER FILE: a plugin is started from it in the place of the
    ///     one that runs (`plugin_started_again`). If it does not start,
    ///     the one that runs keeps running.
    ///   - THE NODE COULD NOT BE ASKED: nothing is known, so nothing
    ///     changes, and the next view that is entered asks.
    fn asked(&mut self, app: &str, seen: u32, forks: u64, answer: Result<crate::apps::Again>) {
        self.asking.remove(app);
        let same_branch = forks == self.forks;
        let as_of = |block: u32| match (same_branch, block) {
            (false, _) => 0,
            (true, 0) => seen,
            (true, block) => block,
        };
        match answer {
            Ok(crate::apps::Again::Same { etag, block }) => {
                self.apps.same_as_of(app, etag, as_of(block))
            }
            Ok(crate::apps::Again::Other { bytes, mut running }) => {
                if !self.broker.has(app) {
                    return;
                }
                running.as_of = as_of(running.as_of);
                let started = self
                    .apps
                    .plugin_of(app, &bytes)
                    .and_then(|code| code.start());
                if started.is_ok() {
                    self.apps.runs(app, running);
                }
                self.plugin_started_again(app, started);
            }
            Err(error) => crate::dev_log(&format!(
                "{app}: its client plugin could not be asked for again: {error:#}"
            )),
        }
    }

    /// The block no read of this session is answered below: what was
    /// asked for (`--at-least-block`), and the block of the session's own
    /// last applied transaction (where the node named none: the block its
    /// reply was of). A client reads its own writes: an answer
    /// the node gives as of an earlier block (another node's, or one that
    /// was on its way) is asked for once more when the node says that
    /// block ([`answer_at_least`]), whichever plugin reads.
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

    /// What a read for `app`'s plugin waits with, should the node answer
    /// it as of too early a block ([`answer_at_least`]).
    fn waits(&self, app: &str) -> Waits {
        Waits {
            app: app.to_string(),
            tx: self.tx.clone(),
            says: self.says.subscribe(),
        }
    }

    /// A READ FOR `app`'s PLUGIN WAS ANSWERED as of block `answered`, and
    /// had been made for block `asked` or later ([`answer_at_least`]).
    ///   - UNDER IT (the node answered under it twice, or the event socket
    ///     is down and says no block): the plugin has the answer as it is,
    ///     and THE PERSON IS TOLD that what the app shows may be without
    ///     the last change. The app is marked (`behind`), for a terminal
    ///     with a screen to say so; a terminal with no screen (a command's
    ///     run) has one line on its error stream, at once.
    ///   - AT OR ABOVE the block the app's mark asked for: the mark goes.
    ///     (An answer of a block below that, or one that says no block,
    ///     leaves it: nothing is known from it of what was missing.)
    /// The host asks nothing more by itself: the next ask is the plugin's
    /// own next read, which is the person's next action.
    fn judged(&mut self, app: String, asked: u32, answered: Option<u32>) {
        match answered {
            Some(answered) if answered < asked => {
                let line = format!("{app}: the network answered as of block {answered}, before block {asked} that was asked for: what is shown may be without the last change");
                crate::dev_log(&line);
                if self
                    .seats()
                    .into_iter()
                    .any(|seat| !self.term(seat).can_present)
                {
                    (self.to_error_stream)(&line);
                }
                self.behind.insert(app, Behind { asked, answered });
            }
            Some(answered) => {
                if self
                    .behind
                    .get(&app)
                    .is_some_and(|mark| answered >= mark.asked)
                {
                    self.behind.remove(&app);
                }
            }
            None => {}
        }
    }

    /// A subscription of `app`'s came to nothing: the next is held back.
    fn sub_failed(&mut self, app: &str) {
        let failures = self.failed_subs.get(app).map_or(0, |(n, _)| *n) + 1;
        self.failed_subs
            .insert(app.to_string(), (failures, Instant::now()));
    }

    fn events_socket(&mut self) -> &mpsc::UnboundedSender<events::Command> {
        if self.socket.is_none() {
            let (commands, receiver) = mpsc::unbounded_channel();
            let (events_tx, mut events_rx) = mpsc::unbounded_channel();
            tokio::spawn(events::run(
                self.node.clone(),
                self.own_listeners(),
                receiver,
                events_tx,
            ));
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
    /// device. Read again at every use: it is small, and another clpsi of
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
    /// said no), and no other terminal is asked in its place.
    pub(crate) fn ask(&mut self, seat: Option<SeatId>, question: Question) {
        let open = self.questions_open();
        match seat.and_then(|seat| self.terminals.get_mut(&seat)) {
            Some(terminal) => {
                terminal.questions.push_back(question);
                if !open {
                    self.question_since = Some(self.now());
                }
            }
            None => self.decide(seat, question, Answer::Gone),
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
                for (call, _) in waiting {
                    self.broker.host_fail(call, &failure(kind::HOST, ASK_ENDED));
                }
            }
            // ALLOW is kept as on and answered true; NOT NOW is kept as off
            // and answered false, and from then on only `clpsi background`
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
                for (call, _) in waiting {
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
    // PROTOTYPE: clpsi assembles, signs and pushes the transaction itself
    // (with the psibase library). In the design this is the work of the
    // `transact` client plugin and of `auth-sig`'s, which are not moved yet.

    /// `by`: for each piece of evidence, the app whose plugin attached it (the broker's word: `Submit::evidence_by`).
    fn submit(
        &mut self,
        call: HostCall,
        actions: Vec<TxAction>,
        evidence: Vec<Evidence>,
        by: Vec<String>,
    ) -> Result<()> {
        // WHICH VIEW ASKED, before anything else: a transaction that no
        // view's open request accounts for (one a plugin starts from an
        // event or a timer) is refused here, whatever it is sent with.
        // Nothing of it is packed, approved or kept. ONE WAY THROUGH for
        // one with no view's request at its root at all (`root` 0): the
        // app's own, SENT IN THE BACKGROUND by the rule every host keeps
        // ([`Driver::in_background`]), for a terminal that has the app's
        // view open. What that rule refuses is refused in the same words
        // as ever, and then which condition failed.
        // (THE WORDS of one sent in the background: what its plugin gave
        // `submit_under`, by the broker's word. They go with it to where it
        // is sent, and are what the person is told then.)
        let background: Option<String> = (call.root == 0).then(|| {
            self.broker
                .permission_of(call.id)
                .unwrap_or_default()
                .to_string()
        });
        let seat = match &background {
            Some(words) => self
                .in_background(&call, &actions, !evidence.is_empty(), Some(words))
                .map_err(|why| anyhow!("{}", crate::background::not_in_background(&why)))?,
            None => self
                .view_that_asked(&call)
                .map_err(|why| anyhow!("{}", failure(kind::HOST, why)))?,
        };
        // The broker checked the evidence; the host checks once more what
        // it is about to sign: the bounds, never a key verifier, and never
        // on a transaction the user would have to be asked about.
        if !evidence.is_empty() {
            if let Some(why) = psibase_client_plugin::host::evidence_out_of_bounds(&evidence) {
                return Err(anyhow!("{why}"));
            }
            if let Some(piece) = evidence.iter().find(|piece| {
                psibase_client_plugin::host::KEY_VERIFIERS.contains(&piece.verify_service.as_str())
            }) {
                return Err(anyhow!(
                    "{} checks the signatures of accounts: no evidence names it",
                    piece.verify_service
                ));
            }
            if call.confirm {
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
                        let whose = if *by == call.app {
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
                eprintln!("clpsi: {said}");
            }
        }
        // THE GUARDED SERVICES AND THE FRONTS, by the one rule every host
        // keeps (`psibase_broker::broker::guarded_refusal`; the browser's is
        // consent.ts): asked about or not, such a transaction is not signed.
        if let Some(why) = psibase_broker::broker::guarded_refusal(
            &call.origin,
            &call.app,
            call.under.as_deref(),
            &call.joined,
        ) {
            return Err(anyhow!("{why}"));
        }
        let sender = AccountNumber::from_exact(&self.user)
            .map_err(|_| anyhow!("not an account: {}", self.user))?;
        let mut packed = Vec::new();
        for action in actions {
            // The service is the broker's word: the app of the plugin that
            // added the action. A plugin has no way to name another.
            let service = AccountNumber::from_exact(&action.service)
                .map_err(|_| anyhow!("not a service: {}", action.service))?;
            let method = MethodNumber::from_str(&action.method)
                .map_err(|_| anyhow!("not a method: {}", action.method))?;
            packed.push(psibase::Action {
                sender,
                service,
                method,
                rawData: action.data.into(),
            });
        }
        let id = call.id;
        crate::dev_log(&format!(
            "transaction for {} (origin {}{}): {}",
            call.app,
            call.origin,
            if call.confirm {
                ", the user is asked".to_string()
            } else if !call.joined.is_empty() {
                // (gofractally/psibase#2463: each of these apps' own plugins said the user allowed its actions.)
                format!(
                    ", allowed by {}",
                    call.joined
                        .iter()
                        .map(|j| format!("{} ({})", j.service, j.how))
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
            (seat, call.app.clone(), packed.clone(), evidence, background),
        );
        // The signed-in user's own view asked its own app's plugin to act
        // on its own service: nothing is asked (the vault is unlocked once
        // per run). What crosses apps is asked.
        if !call.confirm {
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

    /// The user said yes: the key, then the tapos, then the push.
    fn approved(&mut self, id: u64) {
        let Some((seat, app, _, _, background)) = self.waiting.get(&id) else {
            return;
        };
        let (seat, app, background) = (*seat, app.clone(), background.is_some());
        let Some(key) = self.key.clone() else {
            self.waiting.remove(&id);
            return self.broker.host_fail(
                id,
                &failure(
                    kind::HOST,
                    "no key for this account: `clpsi key import`, then `clpsi login`",
                ),
            );
        };
        // Locked: the passphrase THIS terminal's person gave beforehand
        // opens it; else the one clpsi keeps for this key, as THIS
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
                    &failure(kind::HOST, "the key is locked: set CLPSI_PASSPHRASE"),
                );
            } else {
                return self.ask(
                    seat,
                    Question {
                        app,
                        title: "Passphrase of your key".to_string(),
                        lines: vec![format!(
                            "The key `{key}` in clpsi's vault signs this transaction."
                        )],
                        kind: QuestionKind::Passphrase { call: id },
                    },
                );
            }
        }
        // The chain's head is on the socket with every block, with its
        // time: a transaction then costs one request. Without a socket
        // (nothing subscribed yet) it is fetched.
        match self.head {
            Some(head) => {
                self.tapos_from_socket = Some(true);
                self.push(
                    id,
                    psibase::HeadTapos {
                        block_num: head.block,
                        time: TimePointSec::from_ticks(head.time),
                        ref_block_suffix: head.ref_block_suffix,
                        ref_block_index: head.ref_block_index,
                    },
                );
            }
            None => {
                self.tapos_from_socket = Some(false);
                let (node, tx) = (self.node.clone(), self.tx.clone());
                tokio::spawn(async move {
                    let result = node.tapos_head().await.map(|t| t.head());
                    let _ = tx.send(Msg::Tapos { id, result });
                });
            }
        }
    }

    /// Signs the waiting transaction against `head` and sends it.
    ///
    /// IT IS SEQUENCED (gofractally/psibase#2512): it is signed after a
    /// person's confirmation, by a key that may ask for its passphrase,
    /// and this is reached only when all of that is done; still, it is a
    /// person's transaction, and every signer of a person's account uses
    /// the one mode. Its sequence is the HEAD BLOCK'S time in seconds, or
    /// one above the last this process signed for the first action's
    /// sender (`psibase::next_sequence`); it is good for 120 blocks after
    /// `head`. This computer's clock is not read.
    fn push(&mut self, id: u64, head: psibase::HeadTapos) {
        let Some((seat, app, actions, evidence, background)) = self.waiting.remove(&id) else {
            return;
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
        // here, where the key is reached (the chain's head may have been
        // fetched meanwhile): a view of the app is still open, and the
        // switch, read again, is still on.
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
        let signed = (|| -> Result<(Vec<u8>, String)> {
            let first = first.ok_or_else(|| anyhow!("a transaction with no action"))?;
            let transaction = Transaction {
                tapos: head.sequenced_tapos(first),
                actions,
                // Evidence: its claims, in the plugin's order. The key's
                // own claim is put before them (`prepare`), and the
                // signature before their proofs (`assemble_with`). They are
                // the plugin's bytes: nothing here reads them, and which
                // key signs does not depend on them.
                claims: evidence
                    .iter()
                    .map(|piece| {
                        Ok(psibase::Claim {
                            service: AccountNumber::from_exact(&piece.verify_service)
                                .map_err(|_| anyhow!("not a service: {}", piece.verify_service))?,
                            rawData: piece.claim.clone().into(),
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            };
            let key = self.key.clone().unwrap_or_default();
            // The transaction with the key's claim, and its digest.
            let (packed, digest) = self.vault.prepare(&key, transaction)?;
            // What reaches the vault is the broker's decision: a digest,
            // for a transaction it handed out, once. clpsi only carries it
            // to the vault's process and the signature back.
            let call = self
                .broker
                .sign(id, digest.to_vec())
                .map_err(|why| anyhow!("{}", failure(kind::HOST, why)))?;
            let signature = self.vault.sign_digest(&key, &call.digest)?;
            let txid: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            Ok((
                VaultClient::assemble_with(
                    packed,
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
        // person is told of it when its answer is known (`Msg::Done`), or
        // that this run ended first. What was refused above was not signed,
        // and is not told.
        if let Some(words) = background {
            self.acting.insert(id, (seat, app, words));
        }
        let (node, tx) = (self.node.clone(), self.tx.clone());
        // What `transact` says when the sender's auth service refuses the claim.
        let refused_key = format!("Authorization for {} -> ", self.user);
        // The block this client's state is of: the node tries the
        // transaction at that block or later, and not before.
        let after = self.push_after(seat);
        crate::dev_log(&match after {
            Some(block) => {
                format!("transaction {txid}: pushed once, to be tried at or after block {block}")
            }
            None => format!("transaction {txid}: pushed once"),
        });
        tokio::spawn(async move {
            // Pushed for `block`: the node answers at once with the
            // failure of its trial run, or when the transaction's block
            // is published. ONE push: a refusal is a refusal, "not tried" is
            // said as that, and neither is sent again (see `NOT_TRIED`).
            let pushed = node.push(signed, after).await;
            if let Ok(crate::node::PushAnswer::NotTried(words)) = &pushed {
                crate::dev_log(&format!(
                    "transaction {txid}: NOT TRIED by the node, and not sent again: {words}"
                ));
            }
            // Refused for its sequence: this process's next one for the
            // account is above the chain's last, which the node named.
            if let (Some(first), Some(last)) = (first, sequence_refusal_of(&pushed)) {
                psibase::next_sequence(first, TimePointSec::from_ticks(last as i64));
            }
            let (result, applied) = outcome_of(pushed, txid, &refused_key);
            if let Some(applied) = applied {
                let _ = tx.send(Msg::AppliedAt(applied));
            }
            let _ = tx.send(Msg::Done { id, result });
        });
    }
}

/// What a terminal gave its broker process for its connection goes with
/// the connection ([`Driver::detach`]): the passphrase given beforehand,
/// and everything it lent of what clpsi keeps (the kept passphrase of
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
            asked_again: false,
            waits_for: None,
            answered: Some(1332),
            answered_at: None,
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

    #[test]
    fn an_apps_verify_services_are_its_own_account_and_its_owners_package_with_it_owned_by_that_owner_now(
    ) {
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
            // A package that lists a key verifier with the app.
            package("bridgeco", &["ethbridge", "verify-sig", "verify-k1"]),
        ];
        let now = owned(&[
            ("ethbridge", "bridgeco"),
            ("r-ethbridge", "bridgeco"),
            ("ethrelay", "bridgeco"),
            ("verify-eth", "bridgeco"),
            ("verify-evil", "mallory"),
            ("verify-btc", "bridgeco"),
            ("verify-sig", "bridgeco"),
            ("verify-k1", "bridgeco"),
        ]);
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
        assert_eq!(
            allowed_verifiers("verify-sig", Some("root"), &[], &[]).len(),
            0
        );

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
            "verify-sig",
        ]);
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
        // A key verifier is refused though a real package installs it beside the app.
        let with_key = [package(
            "root",
            &["relay", "verify-rly", "verify-sig", "verify-k1"],
        )];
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

    /// The chain's key verifiers, as the `psibase` crate lists them for
    /// each key type, are all in the runtime's `KEY_VERIFIERS` (what no
    /// evidence may name). A key type added there, with its verifier,
    /// fails here until the verifier is added to that list.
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
    /// account: its code hash in hex and its flags by their names.
    struct Played {
        /// The accounts: the name each is registered under, its owner on
        /// `auth-delg` (empty: none) and its auth service.
        accounts: Vec<(&'static str, &'static str, &'static str)>,
        /// The installed packages: the owner, and the accounts, each of
        /// which the package installs as a service.
        packages: Vec<(&'static str, Vec<&'static str>)>,
        /// The code rows: the account, its code hash and its flags.
        code: Vec<CodeRow>,
    }

    /// A code row of the played chain: the account, its code hash (hex)
    /// and the names of its flags.
    type CodeRow = (&'static str, &'static str, Vec<&'static str>);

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
                    .find(|(name, _, _)| account_said(text) == Some(number(name)));
                let answer = match (service, row) {
                    ("setcode", _) => match code {
                        Some((_, hash, flags)) => json!({"codeHash": hash, "flags": flags}),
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
    /// row, or none.
    fn a_folder(
        (app, validator): (&'static str, &'static str),
        exists: bool,
        code: Option<(&'static str, &[&'static str])>,
    ) -> Played {
        let mut accounts = vec![(app, "", "auth-sig")];
        if exists {
            accounts.push((validator, "", "auth-sig"));
        }
        Played {
            accounts,
            packages: Vec::new(),
            code: code
                .map(|(hash, flags)| (validator, hash, flags.to_vec()))
                .into_iter()
                .collect(),
        }
    }

    // An app folder's validator (`server/validate.wasm`, the code of the
    // app's sub-account 255) is its app's own plugin's to name where the
    // chain says NOW that the account exists, that it has code, and that
    // its code row is flagged as a verify service.
    #[tokio::test]
    async fn an_apps_flagged_validator_is_its_plugins_to_name() {
        for own in OWN {
            let (app, validator) = own;
            assert_eq!(number(validator).value, number(app).value + 255);
            assert_eq!(number(app).is_hashed(), app != "ethrelay");
            let chain = a_folder(own, true, Some((SOME_CODE, &["isVerify"])));
            assert_eq!(chain.verifiers(app).await, [app, validator], "{app}");
            // (A hash in small letters, and other flags beside the one.)
            let flags = ["allowSubjectiveMode", "isVerify", "allowCallbackMode"];
            let small: &'static str = SOME_CODE.to_lowercase().leak();
            let chain = a_folder(own, true, Some((small, &flags)));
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
            code: vec![("ethrelay+255", SOME_CODE, vec!["isVerify"])],
        };
        assert_eq!(
            chain.verifiers("ethrelay").await,
            ["ethrelay", "ethrelay+255", "verify-rly"]
        );
    }

    // The rule itself: the three things the chain says, all of them, and
    // the app's own sub-account 255 and no other account.
    #[test]
    fn an_apps_validator_is_named_where_it_exists_has_code_and_verifies() {
        let all = ValidatorNow {
            exists: true,
            has_code: true,
            verifies: true,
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
                ValidatorNow {
                    verifies: false,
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
        assert_eq!(
            allowed_with(
                "ethrelay",
                Some("bridgeco"),
                &[package(
                    "bridgeco",
                    &["ethrelay", "verify-sig", "verify-rly"]
                )],
                &[
                    (number("verify-sig"), number("bridgeco")),
                    (number("verify-rly"), number("bridgeco"))
                ],
                all
            ),
            ["ethrelay", "ethrelay+255", "verify-rly"]
        );
    }

    // Not where the account does not exist, has no code, or its code is
    // not flagged: each scene lacks one of the three.
    #[tokio::test]
    async fn a_validator_the_chain_does_not_flag_is_not_named() {
        for own in OWN {
            let (app, _) = own;
            let flagged: (&str, &[&str]) = (SOME_CODE, &["isVerify"]);
            // No such account, though a code row of its number is flagged
            // (`setcode.setFlags` writes a row for any number).
            let chain = a_folder(own, false, Some(flagged));
            assert_eq!(chain.verifiers(app).await, [app], "{app}");
            // The account, and no code row.
            let chain = a_folder(own, true, None);
            assert_eq!(chain.verifiers(app).await, [app], "{app}");
            // A flagged row without code, and one whose hash is no hash.
            for hash in [NO_CODE, "8F43", NO_HASH, ""] {
                let chain = a_folder(own, true, Some((hash, &["isVerify"])));
                assert_eq!(chain.verifiers(app).await, [app], "{app}, {hash:?}");
            }
            // Code that is not flagged as a verify service: no flag, every
            // other flag, and what only looks like the flag.
            let others = ["isPrivileged", "allowSubjectiveMode", "allowCallbackMode"];
            let near = ["isverify", "isVerify ", "IsVerify", "isVerifyService"];
            for flags in [&[][..], &others[..], &near[..]] {
                let chain = a_folder(own, true, Some((SOME_CODE, flags)));
                assert_eq!(chain.verifiers(app).await, [app], "{app}, {flags:?}");
            }
        }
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
                ("ethrelay+1", SOME_CODE, vec!["isVerify"]),
                ("ethrelay+254", SOME_CODE, vec!["isVerify"]),
            ],
        };
        assert_eq!(chain.verifiers("ethrelay").await, ["ethrelay"]);
        chain.accounts.push(("ethrelay+255", "", "auth-sig"));
        chain
            .code
            .push(("ethrelay+255", SOME_CODE, vec!["isVerify"]));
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
                ("ethrelay+255", SOME_CODE, vec!["isVerify"]),
                ("ethbridge+255", SOME_CODE, vec!["isVerify"]),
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
                ("ethrelay+255", SOME_CODE, vec!["isVerify"]),
                ("ethbridge+255", SOME_CODE, Vec::new()),
                ("ethbridge+7", SOME_CODE, vec!["isVerify"]),
            ],
        };
        // (The bridge's own validator is not flagged: it is not named
        // either, for all the package and `auth-delg` say.)
        assert_eq!(
            chain.verifiers("ethbridge").await,
            ["ethbridge", "ethrelay", "verify-eth"]
        );
    }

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
        // (`verify-sig` stays in the list though no such service is installed on head today.)
        assert!(psibase_client_plugin::host::KEY_VERIFIERS.contains(&"verify-sig"));
    }

    // -----------------------------------------------------------------
    // Several terminals on one driver (a broker process)

    use crate::apps::tests::Sites;
    use crate::events::Head;
    use crate::views::tests::Fake;
    use psibase_broker::broker::{Asker, Joined};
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

    /// The same for `user`, with the plugin of `app`.
    fn a_driver_of(name: &str, outside: bool, user: &str, app: &str) -> (Driver, Fake, OwnHome) {
        a_driver_at(name, outside, user, app, Sites::default())
    }

    /// The same, with `sites` as the node that answers for the apps' sites.
    pub(crate) fn a_driver_at(
        name: &str,
        outside: bool,
        user: &str,
        app: &str,
        sites: Sites,
    ) -> (Driver, Fake, OwnHome) {
        let dir =
            std::env::temp_dir().join(format!("clpsi-driver-test-{}-{name}", std::process::id()));
        a_driver_in(dir, outside, user, app, sites)
    }

    /// The same on the home `dir` (for a test that binds a socket in it:
    /// a socket's path has a small bound, and the test gives a short one).
    pub(crate) fn a_driver_in(
        dir: PathBuf,
        outside: bool,
        user: &str,
        app: &str,
        sites: Sites,
    ) -> (Driver, Fake, OwnHome) {
        std::fs::create_dir_all(&dir).unwrap();
        let home = Home(dir.clone());
        let api = "http://psibase.localhost:1/";
        let apps = Apps {
            engine: crate::wasm::engine().unwrap(),
            dev: HashMap::new(),
            site: std::sync::Arc::new(sites),
            node: crate::apps::NodeArgs {
                api: api.to_string(),
                proxy: None,
                ca: None,
                local: false,
                token: None,
            },
            home: home.clone(),
            running: Default::default(),
        };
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
    /// as `clpsi login` is: tkbznonku's number's text is refused, and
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
        let actions = vec![host::Action {
            method: "credit".to_string(),
            data: vec![1, 2],
        }];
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
        // or a tapos; none is open in the broker; no host call of it is
        // open, so the vault cannot be asked to sign for it; the key and
        // the chain's head were never reached.
        assert!(driver.waiting.is_empty(), "no transaction waits");
        assert_eq!(driver.broker.open_transactions(), 0);
        assert!(
            driver.tapos_from_socket.is_none(),
            "it never came to the key, the tapos or the push"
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
    /// terminal asks, and nobody's transaction finds it open too), and the
    /// chain's head is known, so a transaction that is approved is signed
    /// at once. Nothing is pushed: the push is a task, and these tests
    /// never let one run.
    fn alice_can_sign(driver: &mut Driver, home: &OwnHome) {
        has_a_locked_key(driver, home);
        let key = driver.user.clone();
        driver.vault.unlock(&key, "a passphrase").unwrap();
        assert!(driver.vault.is_unlocked(&key));
    }

    /// The driver's user has a key in a vault of this test's own, LOCKED
    /// (its passphrase: "a passphrase"), and the chain's head is known.
    fn has_a_locked_key(driver: &mut Driver, home: &OwnHome) {
        let key = driver.user.clone();
        driver.vault = VaultClient::of_a_test(&Home(home.0.clone()));
        driver.vault.generate(&key, "a passphrase").unwrap();
        // (Locked and opened again with its password, the vault holds no key open.)
        driver.vault.lock_now().unwrap();
        driver.vault.unlock_vault("a test's own password").unwrap();
        assert!(!driver.vault.is_unlocked(&key), "the key is locked");
        driver.key = Some(key);
        driver.head = Some(Head {
            block: 7,
            time: 1_800_000_000,
            ref_block_suffix: 0,
            ref_block_index: 0,
        });
    }

    /// Whether the plugin's request `number` was SIGNED and handed to be
    /// pushed, since this was last asked: it got past the key to the tapos
    /// (`tapos_from_socket`), nothing of it waits, and the plugin has no
    /// answer yet (a signature that was not made is answered at once, with
    /// why; the push's answer never comes here).
    fn was_signed(driver: &mut Driver, plugin: &Fake, number: u64) -> bool {
        driver.tapos_from_socket.take() == Some(true)
            && driver.waiting.is_empty()
            && plugin.replies(number).is_empty()
    }

    /// That nothing reached a key, and nothing is kept to reach one later.
    #[track_caller]
    fn nothing_was_signed(driver: &Driver) {
        assert!(
            driver.tapos_from_socket.is_none(),
            "a transaction went to the key and the tapos"
        );
        assert!(driver.waiting.is_empty(), "a transaction waits");
    }

    fn pay() -> Vec<host::Action> {
        vec![host::Action {
            method: "pay".to_string(),
            data: vec![],
        }]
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
        // `clpsi open --yes`, `clpsi call --yes`: one terminal, 0, whose view is the broker's member.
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

    /// The home's session file as ANOTHER PROCESS leaves it (`clpsi
    /// login`, `clpsi logout` in another terminal): `user` signed in, with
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
        // NOBODY SITS AT THIS PROCESS (`clpsi call`): it noted no session, and a look reads nothing.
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
        // `clpsi open --private`: one terminal, 0, whose view is the broker's member.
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
        assert_eq!(refusal(&shop, 63), over);
        assert!(!was_signed(&mut driver, &shop, 63));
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
        assert_eq!(refusal(&shop, 64), over);
        assert!(!was_signed(&mut driver, &shop, 64));
    }

    #[tokio::test]
    async fn a_transaction_that_waited_while_its_terminal_left_is_not_signed_for_nobody() {
        // A shared transaction that needs no question (shop's plugin said the user allowed its action) waits
        // for the fuel app's plugin; terminal 1, whose view asked for it, leaves meanwhile. The broker hands
        // it out with the view's request it was stamped with: this process's own record says that is over.
        let (mut driver, shop, _one, _two, home) = two_terminals("unasked-left");
        let mall = a_mall(&mut driver);
        let fuel = Fake::default();
        assert!(driver.broker.add_plugin("vserver", Box::new(fuel.clone())));
        driver.broker.set_fuel_app("vserver");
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
        let receive = vec![host::Action {
            method: "receive".to_string(),
            data: vec![],
        }];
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
        driver.broker.notify("vserver", "poke", vec![]);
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
                service: service.to_string(),
                method: "pay".to_string(),
                data: vec![],
            })
            .collect()
    }

    /// What `submit` makes of `call` with one action of each of `services`: "taken", or its refusal.
    fn tried(driver: &mut Driver, call: HostCall, services: &[&str]) -> String {
        match driver.submit(call, actions_of(services), Vec::new(), Vec::new()) {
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
                    under: Some("shop".to_string()),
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
                        service: "mall".to_string(),
                        how: "once".to_string(),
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
                .view_that_asked(&a_submit(0))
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
        // The view's open request itself: taken, and it goes to the key.
        assert_eq!(tried(&mut driver, a_submit(root), &["shop"]), "taken");
        assert_eq!(driver.tapos_from_socket.take(), Some(true));
        // And no longer once its terminal has left.
        driver.detach(1);
        assert_eq!(
            tried(&mut driver, a_submit(root), &["shop"]),
            NO_LONGER_OPEN
        );
        nothing_was_signed(&driver);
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
            under: Some(app.to_string()),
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

    /// The chain's head, as the node gives it when it is asked.
    fn a_head() -> psibase::HeadTapos {
        psibase::HeadTapos {
            block_num: 7,
            time: TimePointSec::from_ticks(1_800_000_000),
            ref_block_suffix: 0,
            ref_block_index: 0,
        }
    }

    /// Exchange1's plugin sends in the background while the chain's head is
    /// not known: the transaction waits for it. Its number in the broker.
    #[track_caller]
    fn sends_and_waits_for_the_head(driver: &mut Driver, plugin: &Fake, number: u64) -> u64 {
        driver.head = None;
        sends_unasked(driver, plugin, number, WORDS);
        assert_eq!(driver.tapos_from_socket.take(), Some(false));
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
            driver.handle(Msg::Tapos {
                id,
                result: Ok(a_head()),
            });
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
        // `clpsi open --yes`, with no view of exchange1 opened: `--yes` is not what sends anything.
        let (mut driver, ex, _home) = own("bg-own");
        driver.terminal(0).unattended = Some(Unattended { approve: true });
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert_eq!(refusal(&ex, 60), not_sent("no view of exchange1 is open"));
        nothing_was_signed(&driver);
        // `clpsi exchange1 <command>`, `clpsi call`, `clpsi session`: the run stands in for the app's view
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
            driver.in_background(&sent_under(EX), &actions_of(&[EX]), false, None),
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
        driver.in_background(call, &actions_of(services), false, Some(WORDS))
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
            judged(&driver, &with_fuel(2), &["tokens", "vserver", EX]),
            Err(needs_fuel.to_string())
        );
        assert_eq!(
            judged(&driver, &with_fuel(1), &["vserver", EX]),
            Err(needs_fuel.to_string())
        );
        // Said from the broker's count alone, before the switch is read: with the switch off it is still
        // what the plugin is told.
        switches(&driver).set(EX, false, None, 2).unwrap();
        assert_eq!(
            tried(&mut driver, with_fuel(2), &["tokens", "vserver", EX]),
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
                        service: "tokens".to_string(),
                        how: "standing".to_string(),
                    }],
                    ..sent_under(EX)
                },
                "a transaction several apps' plugins built is not sent in the background"
                    .to_string(),
            ),
            (a_submit_of(EX, 0), alone.to_string()),
            (
                HostCall {
                    under: Some("chat2".to_string()),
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
        for (call, why) in cases {
            assert_eq!(judged(&driver, &call, &[EX]), Err(why));
        }
        assert_eq!(
            driver.in_background(&sent_under(EX), &actions_of(&[EX]), true, Some(WORDS)),
            Err("a transaction with evidence is not sent in the background".to_string())
        );
        // Through the broker and `submit`: a plain `submit` of the plugin's own accord; and evidence.
        asks_host(&mut driver, &ex, EX, None, 60, "submit", &(pay(),));
        assert_eq!(refusal(&ex, 60), not_sent(&plain_submit(EX)));
        let proof = vec![Evidence {
            verify_service: EX.to_string(),
            claim: vec![1],
            proof: vec![2],
        }];
        assert_eq!(
            driver
                .submit(
                    sent_under(EX),
                    actions_of(&[EX]),
                    proof,
                    vec![EX.to_string()]
                )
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

    // ------------------------------------------------ the person is told
    //
    // EVERY TRANSACTION SENT IN THE BACKGROUND IS TOLD TO THE PERSON, ONCE,
    // when the network's answer is known. (These tests hand the answer in
    // as the push's task would: `Msg::Done`. No push runs.)

    /// What the driver's terminals WITH NO SCREEN are told on their error
    /// stream, from here on.
    fn error_stream(driver: &mut Driver) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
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
        driver.handle(Msg::Done {
            id: on_their_way[0],
            result,
        });
        driver.settle();
        on_their_way[0]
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
        let id = the_answer_comes(&mut driver, Ok(b"applied".to_vec()));
        // Terminal 1, where exchange1's view is open, is told: clpsi's sentence, and the app's words apart
        // from it, as its plugin gave them.
        assert_eq!(driver.term(1).acted, [told("It was applied.")]);
        // No other terminal is; and a terminal with a screen has nothing on its error stream.
        assert!(driver.term(2).acted.is_empty());
        assert!(stream.lock().unwrap().is_empty());
        // The plugin has its answer as ever.
        let answers = ex.replies(60);
        assert!(
            answers.len() == 1 && answers[0].1 == b"applied",
            "{answers:?}"
        );
        // ONCE: an answer handed in again tells nothing more.
        driver.handle(Msg::Done {
            id,
            result: Ok(vec![]),
        });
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
        driver.handle(Msg::Tapos {
            id,
            result: Ok(a_head()),
        });
        driver.settle();
        assert_eq!(refusal(&ex, 62), not_sent(&switched_off(EX, "alice7")));
        nobody_was_told(&mut driver, &stream);
        // A TRANSACTION EXCHANGE1'S VIEW ASKED FOR (the person's own request), with the switch on: signed,
        // sent, applied. The person asked for it: it is not told.
        switches(&driver).set(EX, true, None, 3).unwrap();
        driver.head = None;
        let serving = a_view_asks(&mut driver, &ex, &view, 1, EX, 7);
        asks_host(&mut driver, &ex, EX, Some(serving), 63, "submit", &(pay(),));
        let id = *driver.waiting.keys().next().expect("it waits for the head");
        driver.handle(Msg::Tapos {
            id,
            result: Ok(a_head()),
        });
        driver.settle();
        assert!(
            driver.waiting.is_empty() && ex.replies(63).is_empty(),
            "signed"
        );
        driver.handle(Msg::Done {
            id,
            result: Ok(b"applied".to_vec()),
        });
        driver.settle();
        assert_eq!(ex.replies(63).len(), 1, "the plugin has its answer");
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
        // Terminal 1, where exchange1's view is open, has NO SCREEN: one line on its error stream, clpsi's
        // part first; and not before the answer.
        sends_unasked(&mut driver, &ex, 60, WORDS);
        assert!(was_signed(&mut driver, &ex, 60));
        assert!(stream.lock().unwrap().is_empty());
        the_answer_comes(&mut driver, Ok(vec![]));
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
        the_answer_comes(&mut driver, Ok(vec![]));
        assert_eq!(driver.term(2).acted, [told("It was applied.")]);
        assert_eq!(*stream.lock().unwrap(), [line]);
    }

    #[tokio::test]
    async fn when_a_commands_run_ends_before_the_answer_the_person_is_told_that_once() {
        // `clpsi exchange1 <command>`, with a broker of its own: one terminal, 0, with no screen, and the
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
        driver.handle(Msg::Done {
            id: first,
            result: Ok(vec![]),
        });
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
                .plugin_call(call)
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
        // THE QUESTION IS CLPSI'S OWN: the setting's name, clpsi's sentence of what the app would like,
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
                "You can change this at any time with `clpsi background`.",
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
        // A clpsi with a broker of its own, a person at its terminal, exchange1's view open there. (It has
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
            // A script (`clpsi exchange1 <command>`, `clpsi call`): a broker of its own, and the run makes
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
                    .plugin_call(an_ask(0, Asker::OwnView))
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
            body: psio::to_pssz(&format!("needs-user: shop {request}: decide in shop")),
            ..Envelope::default()
        });
        driver.broker.notify("shop", "poke", vec![]);
        driver.settle();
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
        // A pql request: its bytes, which are no text, to `/pql`.
        let body = vec![0xff, 0, 0xc3, 0x28];
        assert_eq!(
            sent(host::Query::pql(body.clone()), None),
            Ok((
                7,
                "forum".to_string(),
                "/pql".to_string(),
                body.clone(),
                Some("application/octet-stream".to_string())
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
        view.replies(7)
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
    fn a_clpsi_with_a_broker_of_its_own_has_one_terminal_and_what_its_views_ask_for_is_its() {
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

    /// A clpsi with a broker of its own that a person sits at (a guest's, `clpsi open --private`): its one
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
    fn answered(plugin: &Fake, number: u64) -> Vec<String> {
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
        // `clpsi open --yes --private`: the person's word, given beforehand, for what THEY ask for.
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

    fn kind_and_text(result: Result<Vec<u8>>) -> (String, String) {
        let text = format!("{:#}", result.expect_err("a failure"));
        let (kind, words) = psibase_client_plugin::failure_parts(&text);
        (kind.to_string(), words.to_string())
    }

    #[test]
    fn a_refusal_is_a_refusal_and_not_tried_is_said_as_that() {
        use crate::node::PushAnswer;
        let key = "Authorization for alice -> ";
        let stamp = psibase_client_plugin::stamp::Stamp {
            number: 70,
            id: "7a".repeat(32),
        };
        // Applied: the receipt, and the block the node named, with its id.
        let (result, applied) = outcome_of(
            Ok(PushAnswer::Answered(reply("ok", None))),
            "ab".into(),
            key,
        );
        let receipt: host::Applied = psio::from_pssz(&result.unwrap()).unwrap();
        assert_eq!(
            (receipt.id.as_str(), receipt.block),
            ("ab", Some(stamp.clone()))
        );
        assert_eq!(applied, Some(LastApplied { block: stamp }));
        // Refused by a service in the trial: its own sentence, kind `chain`; nothing applied.
        let (result, applied) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "trial_failed",
                Some("insufficient balance"),
            ))),
            "ab".into(),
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
            "ab".into(),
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
            "ab".into(),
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
        let (result, applied) = outcome_of(Ok(PushAnswer::Answered(passed)), "ab".into(), key);
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
        assert_eq!(applied, None);
        // Not tried: the node's words, kind `host`, and it says that nothing was applied.
        let said = "Not tried: the transaction asked to be tried at or after block 70, and this node's head is at block 68 after 3 s";
        let (result, applied) =
            outcome_of(Ok(PushAnswer::NotTried(said.to_string())), "ab".into(), key);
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
                crate::refusal::PushRefusal::read(&crate::refusal::answer(
                    cause, action, bytes, text,
                ))
                .unwrap(),
            )
        };
        let credit = r#","actionIndex":1,"service":"tokens","method":"credit""#;
        let (result, applied) = outcome_of(
            Ok(refused(credit, "service", "00", "insufficient balance")),
            "ab".into(),
            key,
        );
        assert_eq!(
            kind_and_text(result),
            (kind::CHAIN.to_string(), "insufficient balance".to_string())
        );
        assert_eq!(applied, None);
        // The node's own cause: the sentence of its code.
        let (result, _) = outcome_of(
            Ok(refused(credit, "node", "01000000", "timeout")),
            "ab".into(),
            key,
        );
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
            "ab".into(),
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
            "ab".into(),
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::OUT_OF_FUEL);
        // A sequence that was used: said as "signed elsewhere".
        let used = refused("", "service", "00", "transaction sequence 5 is not above the last of alice, 9: this or a later transaction of the account was applied");
        assert_eq!(sequence_refusal_of(&Ok(refused("", "service", "00", "transaction sequence 5 is not above the last of alice, 9: this or a later transaction of the account was applied"))), Some(9));
        let (result, _) = outcome_of(Ok(used), "ab".into(), key);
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
            "ab".into(),
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::KEY_REPLACED);
        let (result, _) = outcome_of(
            Ok(PushAnswer::Answered(reply(
                "trial_failed",
                Some("alice has insufficient resource balance"),
            ))),
            "ab".into(),
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::OUT_OF_FUEL);
        // The node ended the wait itself: sent, and not known.
        let (result, _) = outcome_of(
            Err(anyhow!(
                "the block the transaction was in was not published (503 Service Unavailable)"
            )),
            "ab".into(),
            key,
        );
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
        let (result, _) = outcome_of(Err(anyhow!("connection reset")), "ab".into(), key);
        assert_eq!(kind_and_text(result).0, kind::UNKNOWN_OUTCOME);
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
            .set_allowed_verifiers("shop", vec![names::typed_number("shop").unwrap().into()]);
        driver
            .broker
            .set_allowed_verifiers("mall", vec![names::typed_number("mall").unwrap().into()]);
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
                verify_service: verify.to_string(),
                claim: vec![7; 32],
                proof: vec![9; 40],
            }]
        };
        let action = || {
            vec![host::Action {
                method: "receive".to_string(),
                data: vec![],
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
                &(handle, action()),
            );
            handle
        };

        // Shop's plugin, handed the transaction, attaches shop's own: taken.
        let handle = open(&mut driver, 10);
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
        asks_host(
            &mut driver,
            &shop,
            "shop",
            Some(at_shop),
            23,
            "tx_prove",
            &(handle, piece("verify-sig")),
        );
        assert!(
            refusal(&shop, 23).contains("checks the signatures of accounts"),
            "{}",
            refusal(&shop, 23)
        );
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
            &(
                handle,
                vec![host::Action {
                    method: "pay".to_string(),
                    data: vec![],
                }],
            ),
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
            &(
                handle,
                vec![host::Action {
                    method: "pay".to_string(),
                    data: vec![],
                }],
            ),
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
        let pay = || {
            vec![host::Action {
                method: "pay".to_string(),
                data: vec![],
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
                &(
                    handle,
                    vec![host::Action {
                        method: "receive".to_string(),
                        data: vec![],
                    }],
                ),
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
        let one = |method: &str| {
            vec![host::Action {
                method: method.to_string(),
                data: vec![],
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
            &(
                handle,
                one(&host::fronted_method("setcode", "setCode")),
                1u8,
            ),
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

        // The view asked, and the host is not on the list: clpsi's own question, at the terminal whose view asked.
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
        // `clpsi shop upload a.txt b.txt -o out/`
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
    // An answer of too early a block (issue 2776: nothing is asked on a
    // clock). The node and the event socket are played: nothing here
    // reaches a node.

    use psibase_client_plugin::stamp::{Stamp, Stamped};

    /// A NODE THAT IS PLAYED: it answers every read as of the block it is
    /// at, counts how often it was asked, and keeps the block each ask
    /// named (0: none). (It fails the read that comes after forty: no
    /// test waits for a client that goes on asking.)
    #[derive(Clone, Default)]
    struct PlayedNode {
        at: std::rc::Rc<std::cell::Cell<u32>>,
        asks: std::rc::Rc<std::cell::Cell<u32>>,
        named: std::rc::Rc<std::cell::RefCell<Vec<u32>>>,
    }

    impl PlayedNode {
        fn at(block: u32) -> PlayedNode {
            let node = PlayedNode::default();
            node.at.set(block);
            node
        }

        async fn read(&self, at_least: u32) -> Result<Stamped> {
            self.asks.set(self.asks.get() + 1);
            self.named.borrow_mut().push(at_least);
            if self.asks.get() > 40 {
                return Err(anyhow!("the node was asked {} times", self.asks.get()));
            }
            Ok(Stamped {
                body: format!("as of block {}", self.at.get()).into_bytes(),
                block: Some(Stamp {
                    number: self.at.get(),
                    id: String::new(),
                }),
            })
        }
    }

    /// The event socket says that `block` became the head.
    fn the_head_is(block: u32) -> events::Event {
        events::Event::Head(Head {
            block,
            time: 1_800_000_000,
            ref_block_suffix: 0,
            ref_block_index: 0,
        })
    }

    /// The event socket's connection is lost.
    fn the_socket_is_lost() -> events::Event {
        events::Event::State(Connection::Reconnecting(failure(
            kind::LOST,
            "the connection dropped",
        )))
    }

    /// A driver whose event socket is live and has said `head`.
    fn a_driver_that_heard(name: &str, head: u32) -> (Driver, OwnHome) {
        let (mut driver, _plugin, home) = a_driver(name, false);
        driver.socket_event(events::Event::State(Connection::Live));
        driver.socket_event(the_head_is(head));
        (driver, home)
    }

    /// `read` to its end, which a test waits for only so long.
    async fn ended(read: impl std::future::Future<Output = Result<Stamped>>) -> Stamped {
        tokio::time::timeout(Duration::from_secs(10), read)
            .await
            .expect("the read did not end")
            .expect("the node could not be read")
    }

    /// WHAT THE READS TOLD THE DRIVER, taken from its channel: how often
    /// that one waits for the socket's blocks, and each answer's block as
    /// (the app, the block asked for, the block answered). What was
    /// judged is handled as the loop would handle it. (That one waits is
    /// not: it opens the event socket, and a test has no node.)
    fn the_reads_told(driver: &mut Driver) -> (usize, Vec<(String, u32, Option<u32>)>) {
        let (mut waits, mut judged) = (0, Vec::new());
        while let Ok(msg) = driver.rx.try_recv() {
            match msg {
                Msg::BlockAwaited => waits += 1,
                Msg::Judged {
                    app,
                    asked,
                    answered,
                } => {
                    judged.push((app.clone(), asked, answered));
                    driver.handle(Msg::Judged {
                        app,
                        asked,
                        answered,
                    });
                }
                _ => panic!("a read told the driver something else"),
            }
        }
        (waits, judged)
    }

    /// THE LOOP THIS REPLACED, as it was: the node asked again every
    /// 300 ms, up to 34 times. Kept here to be measured against.
    async fn the_loop_before(node: &PlayedNode, at_least: u32) -> Result<Stamped> {
        let mut answer = node.read(0).await?;
        for _ in 0..34 {
            if under(&answer, at_least).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            answer = node.read(0).await?;
        }
        Ok(answer)
    }

    /// THE ORDINARY CASE: the session's transaction is in block 77, the
    /// node still answers as of block 76, and a little later block 77 is
    /// its head, which the socket says. The node is asked ONCE more, at
    /// that moment, and the person has the answer no later than with the
    /// loop before. `after`: how long after the early answer the block
    /// comes. (That is the played time of the block, which the test
    /// lets pass: it is not a wait for something to happen.) The figures
    /// are printed.
    ///
    /// FAULTS CAUGHT: the loop before back in its place (four asks where
    /// two are due, when the block comes after 700 ms); no ask when the
    /// block is said; the socket's head not told to who waits; the answer's
    /// block not told to the driver, or told for a read made for no block;
    /// that the read waits not told.
    #[tokio::test]
    async fn an_answer_one_block_early_is_asked_for_once_more_when_the_socket_says_its_block() {
        for after in [Duration::from_millis(120), Duration::from_millis(700)] {
            let node = PlayedNode::at(76);
            let start = Instant::now();
            let (answer, _) = tokio::join!(the_loop_before(&node, 77), async {
                tokio::time::sleep(after).await;
                node.at.set(77);
            });
            let (before, asks_before) = (start.elapsed(), node.asks.get());
            assert_eq!(answer.unwrap().block.unwrap().number, 77);

            let (mut driver, _home) = a_driver_that_heard("early-once", 76);
            let node = PlayedNode::at(76);
            let waits = driver.waits("shop");
            let start = Instant::now();
            let read = answer_at_least("shop", 77, "a test", waits, |block| node.read(block));
            let (answer, _) = tokio::join!(ended(read), async {
                tokio::time::sleep(after).await;
                node.at.set(77);
                driver.socket_event(the_head_is(77));
            });
            let (now, asks_now) = (start.elapsed(), node.asks.get());
            eprintln!("the block came {after:?} after the early answer: the answer of that block after {now:?} with {asks_now} asks; with the 300 ms loop before after {before:?} with {asks_before} asks");
            assert_eq!(answer.block.unwrap().number, 77, "of the block asked for");
            assert_eq!(
                asks_now, 2,
                "asked once, and once more when the socket said the block ({after:?} later)"
            );
            assert!(
                now >= after && now <= before,
                "the block came after {after:?}: answered after {now:?}, with the loop before after {before:?}"
            );
            assert_eq!(
                the_reads_told(&mut driver),
                (1, vec![("shop".to_string(), 77, Some(77))])
            );
            assert!(driver.behind.is_empty());
        }
        // A read made for no block waits for none and tells nothing.
        let (mut driver, _home) = a_driver_that_heard("early-none", 76);
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        ended(answer_at_least("shop", 0, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!(node.asks.get(), 1);
        assert_eq!(the_reads_told(&mut driver), (0, vec![]));
    }

    /// EVERY ASK OF A READ MADE FOR A BLOCK NAMES THAT BLOCK TO THE NODE:
    /// the first, and the one more. A read made for no block names none.
    ///
    /// FAULTS CAUGHT: the first ask, or the one more, names no block.
    #[tokio::test]
    async fn every_ask_of_a_read_made_for_a_block_names_the_block_to_the_node() {
        let (driver, _home) = a_driver_that_heard("early-named", 77);
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        ended(answer_at_least("shop", 77, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!(*node.named.borrow(), [77, 77], "asked, and once more");
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        ended(answer_at_least("shop", 0, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!(*node.named.borrow(), [0]);
    }

    /// The one more answer is of too early a block too (the socket said
    /// block 77; the node that answers reads is at 76 and stays there):
    /// IT IS GIVEN AS IT IS, NOTHING ASKS A THIRD TIME, AND THE PERSON IS
    /// TOLD. The app is marked for a terminal with a screen; a command's
    /// run has a line on its error stream. The mark goes with an answer
    /// for that app of the block it asked for, and with no other.
    ///
    /// FAULTS CAUGHT: the node asked for as long as its answer is early;
    /// no mark; no line, or a line for a terminal that has a screen; a
    /// mark that never goes, or that goes with any answer.
    #[tokio::test]
    async fn an_answer_that_is_early_twice_is_given_as_it_is_and_the_person_is_told() {
        let (mut driver, _home) = a_driver_that_heard("early-twice", 77);
        let lines = error_stream(&mut driver);
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        let answer = ended(answer_at_least("shop", 77, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!(answer.block.unwrap().number, 76, "given as it is");
        assert_eq!(node.asks.get(), 2, "asked once more, and no third time");
        assert_eq!(
            the_reads_told(&mut driver),
            (1, vec![("shop".to_string(), 77, Some(76))])
        );
        let mark = Behind {
            asked: 77,
            answered: 76,
        };
        assert_eq!(driver.behind.get("shop"), Some(&mark));
        let said = lines.lock().unwrap().clone();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("shop: ")
                && said[0].contains("block 76")
                && said[0].contains("block 77"),
            "{said:?}"
        );
        // A terminal with a screen says it on its screen: no line.
        driver.terminal(0).can_present = true;
        let judged = |driver: &mut Driver, app: &str, asked: u32, answered: Option<u32>| {
            driver.handle(Msg::Judged {
                app: app.to_string(),
                asked,
                answered,
            });
        };
        judged(&mut driver, "mall", 77, Some(75));
        assert_eq!(lines.lock().unwrap().len(), 1);
        assert_eq!(driver.behind.len(), 2);
        // What leaves shop's mark: an answer with no block, one of a block
        // below the one the mark asked for, and another app's.
        judged(&mut driver, "shop", 77, None);
        judged(&mut driver, "shop", 70, Some(76));
        judged(&mut driver, "mall", 77, Some(77));
        assert_eq!(driver.behind.get("shop"), Some(&mark));
        assert!(!driver.behind.contains_key("mall"));
        // What takes it: an answer for shop of that block, or a later one.
        judged(&mut driver, "shop", 77, Some(78));
        assert!(driver.behind.is_empty());
    }

    /// WHILE THE SOCKET IS DOWN nothing says a block, so nothing is waited
    /// for: an early answer is given as it is, at once, and the node is
    /// asked no second time. So is one that waits when the socket goes
    /// down. A socket that is being opened is not down: the answer waits
    /// for what it will say.
    ///
    /// FAULTS CAUGHT: a wait for a socket that is down; a second ask
    /// when it is down; a socket that is being opened taken as down.
    #[tokio::test]
    async fn while_the_socket_is_down_an_early_answer_is_given_as_it_is_at_once() {
        let full = || {
            events::Event::State(Connection::NotLive(failure(
                kind::NO_PLACE,
                "the node is busy",
            )))
        };
        let early = |driver: &mut Driver| {
            assert_eq!(
                the_reads_told(driver),
                (1, vec![("shop".to_string(), 77, Some(76))])
            );
        };
        // Down when the answer comes.
        for down in [the_socket_is_lost(), full()] {
            let (mut driver, _home) = a_driver_that_heard("early-down", 76);
            driver.socket_event(down);
            let node = PlayedNode::at(76);
            let waits = driver.waits("shop");
            let answer = ended(answer_at_least("shop", 77, "a test", waits, |block| {
                node.read(block)
            }))
            .await;
            assert_eq!((answer.block.unwrap().number, node.asks.get()), (76, 1));
            early(&mut driver);
        }
        // It goes down while the answer waits. (The read is polled first:
        // it has asked and waits when the socket is said to be lost.)
        let (mut driver, _home) = a_driver_that_heard("early-lost", 76);
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        let read = answer_at_least("shop", 77, "a test", waits, |block| node.read(block));
        let (answer, _) = tokio::join!(ended(read), async {
            assert_eq!(node.asks.get(), 1);
            node.at.set(77);
            driver.socket_event(the_socket_is_lost());
        });
        assert_eq!((answer.block.unwrap().number, node.asks.get()), (76, 1));
        early(&mut driver);
        // Being opened: the answer waits, and is asked for once more when
        // the connection that comes says the block.
        let (mut driver, _plugin, _home) = a_driver("early-opening", false);
        driver.socket_event(events::Event::State(Connection::Connecting));
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        let read = answer_at_least("shop", 77, "a test", waits, |block| node.read(block));
        let (answer, _) = tokio::join!(ended(read), async {
            assert_eq!(node.asks.get(), 1);
            driver.socket_event(events::Event::State(Connection::Live));
            tokio::task::yield_now().await;
            assert_eq!(node.asks.get(), 1, "a connection that said no block yet");
            node.at.set(77);
            driver.socket_event(the_head_is(77));
        });
        assert_eq!((answer.block.unwrap().number, node.asks.get()), (77, 2));
    }

    /// AN ANSWER THAT WAITS FOR ITS BLOCK IS WOKEN BY THE SOCKET'S WORD AND
    /// BY NOTHING ELSE: the read runs as a task of its own, whose polls
    /// are counted. While the socket says nothing: not once in a second
    /// and a half, and the node is not asked. A head below its block: it
    /// looks, and asks nothing. Its block: asked once more.
    ///
    /// FAULT CAUGHT: the loop before back in its place.
    #[tokio::test]
    async fn an_answer_that_waits_for_its_block_is_woken_by_the_socket_and_by_nothing_else() {
        let (mut driver, _home) = a_driver_that_heard("early-rest", 75);
        let node = PlayedNode::at(76);
        let (read, polls) = Polled::of({
            let (node, waits) = (node.clone(), driver.waits("shop"));
            async move { answer_at_least("shop", 77, "a test", waits, |block| node.read(block)).await }
        });
        let outside = async {
            let read = tokio::task::spawn_local(read);
            assert!(
                at_rest(&polls).await,
                "the read is woken while the socket says nothing"
            );
            assert_eq!(node.asks.get(), 1, "asked while its block was not said");
            driver.socket_event(the_head_is(76));
            assert!(at_rest(&polls).await);
            assert_eq!(node.asks.get(), 1, "asked for a block below its own");
            assert!(!read.is_finished());
            node.at.set(77);
            driver.socket_event(the_head_is(77));
            let answer = ended(async { read.await.unwrap() }).await;
            assert_eq!((answer.block.unwrap().number, node.asks.get()), (77, 2));
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A READ THAT WAITS FOR A BLOCK HAS THE EVENT SOCKET OPENED (an app
    /// that only reads has none), and ONE socket serves the driver: the
    /// next read that waits and a subscription use the same. What the
    /// socket says is told to who waits: the head of the connection it
    /// has, that it is down (not so while it is being opened), and how
    /// many blocks it has said in all.
    ///
    /// FAULTS CAUGHT: the socket not opened; the head, or that the socket
    /// is down, not told; a new connection that keeps the old one's head;
    /// the blocks not counted, or counted anew with each connection.
    #[test]
    fn a_read_that_waits_for_a_block_has_the_one_event_socket_opened_and_hears_what_it_says() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, _plugin, _home) = a_driver("early-socket", false);
        assert!(driver.socket.is_none(), "an app that only reads has none");
        driver.handle(Msg::BlockAwaited);
        let socket = driver.socket.clone().expect("the socket was not opened");
        driver.handle(Msg::BlockAwaited);
        assert!(driver.socket.as_ref().unwrap().same_channel(&socket));
        assert!(driver.events_socket().same_channel(&socket));

        let waits = driver.waits("shop");
        let says = |head: u32, down: bool, blocks: u64| Says { head, down, blocks };
        assert_eq!(*waits.says.borrow(), says(0, false, 0));
        let full = events::Event::State(Connection::NotLive(failure(
            kind::NO_PLACE,
            "the node is busy",
        )));
        for (event, said) in [
            (
                events::Event::State(Connection::Connecting),
                says(0, false, 0),
            ),
            (events::Event::State(Connection::Live), says(0, false, 0)),
            (the_head_is(76), says(76, false, 1)),
            (the_head_is(77), says(77, false, 2)),
            (the_socket_is_lost(), says(0, true, 2)),
            (events::Event::State(Connection::Live), says(0, false, 2)),
            (the_head_is(75), says(75, false, 3)),
            (full, says(0, true, 3)),
        ] {
            let what = format!("{event:?}");
            driver.socket_event(event);
            assert_eq!(*waits.says.borrow(), said, "after {what}");
        }
    }

    /// The loop turns a few times: a task that was woken has run.
    async fn turns() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    /// THE WAIT IS BOUNDED IN BLOCKS, AND ON NO CLOCK. The node that
    /// answers is one block short of block 77 and stays there; the
    /// socket is live, and what it says are the blocks of a node that
    /// lags: 70, 71, 72. With the THIRD the answer is given as it is: not
    /// with the second, not later, and not for time that passed. It is
    /// not asked for once more, and the person is told as for every
    /// answer given under its block.
    ///
    /// FAULTS CAUGHT: the bound one block short, or one block long; the
    /// bound counted in time; the blocks counted from the socket's first
    /// and not from the answer.
    #[tokio::test]
    async fn an_answer_that_waits_is_given_as_it_is_when_the_socket_has_said_three_blocks_and_none_was_its_own(
    ) {
        let (mut driver, _plugin, _home) = a_driver("bound-three", false);
        driver.socket_event(events::Event::State(Connection::Live));
        // (A block said before the read does not count for it, and the
        // connection that is there now has said none.)
        driver.socket_event(the_head_is(68));
        driver.socket_event(events::Event::State(Connection::Connecting));
        driver.socket_event(events::Event::State(Connection::Live));
        let node = PlayedNode::at(76);
        let (read, polls) = Polled::of({
            let (node, waits) = (node.clone(), driver.waits("shop"));
            async move { answer_at_least("shop", 77, "a test", waits, |block| node.read(block)).await }
        });
        let outside = async {
            let read = tokio::task::spawn_local(read);
            turns().await;
            assert_eq!(node.asks.get(), 1, "the read has asked, and waits");
            for (said, head) in [(1, 70), (2, 71)] {
                driver.socket_event(the_head_is(head));
                turns().await;
                assert!(!read.is_finished(), "given after {said} blocks");
            }
            assert!(
                at_rest(&polls).await,
                "the read is woken while the socket says nothing"
            );
            assert!(!read.is_finished(), "given for the time that passed");
            driver.socket_event(the_head_is(72));
            turns().await;
            assert!(read.is_finished(), "not given with the third block");
            let answer = read.await.unwrap().unwrap();
            assert_eq!(
                (answer.block.unwrap().number, node.asks.get()),
                (76, 1),
                "given as it is, and not asked for once more"
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
        assert_eq!(
            the_reads_told(&mut driver),
            (1, vec![("shop".to_string(), 77, Some(76))])
        );
        let mark = Behind {
            asked: 77,
            answered: 76,
        };
        assert_eq!(driver.behind.get("shop"), Some(&mark));
    }

    /// AN ANSWER TOO FAR BELOW ITS BLOCK WAITS FOR NOTHING (a block far
    /// ahead was asked for, `--at-least-block`; or the node lags): more
    /// than 3 blocks, by the socket's head, and where the socket has said
    /// none by the answer's own block. It is given as it is at once, the
    /// socket is not asked for, the node is not asked once more, and the
    /// person is told. Exactly 3 below is not too far: that answer
    /// waits, and is asked for once more with the third block, which is
    /// its own.
    ///
    /// FAULTS CAUGHT: the far answer held; too far at 3 blocks, or only at
    /// 5; an answer with no socket's word never too far, or always.
    #[tokio::test]
    async fn an_early_answer_more_than_three_blocks_short_is_given_as_it_is_at_once() {
        let mark = |answered: u32| Behind {
            asked: 77,
            answered,
        };
        // By the socket's head, 4 below (the node that answers is nearer).
        let (mut driver, _home) = a_driver_that_heard("far-socket", 73);
        let node = PlayedNode::at(76);
        let waits = driver.waits("shop");
        let answer = ended(answer_at_least("shop", 77, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!((answer.block.unwrap().number, node.asks.get()), (76, 1));
        assert_eq!(
            the_reads_told(&mut driver),
            (0, vec![("shop".to_string(), 77, Some(76))])
        );
        assert_eq!(driver.behind.get("shop"), Some(&mark(76)));
        // No socket, so no word of it: by the answer's own block, 4 below.
        let (mut driver, _plugin, _home) = a_driver("far-stamp", false);
        let node = PlayedNode::at(73);
        let waits = driver.waits("shop");
        let answer = ended(answer_at_least("shop", 77, "a test", waits, |block| {
            node.read(block)
        }))
        .await;
        assert_eq!((answer.block.unwrap().number, node.asks.get()), (73, 1));
        assert_eq!(
            the_reads_told(&mut driver),
            (0, vec![("shop".to_string(), 77, Some(73))])
        );
        assert_eq!(driver.behind.get("shop"), Some(&mark(73)));
        // 3 below: it waits, through two blocks, and the third is its own.
        let (mut driver, _home) = a_driver_that_heard("far-not", 74);
        let node = PlayedNode::at(74);
        let waits = driver.waits("shop");
        let read = answer_at_least("shop", 77, "a test", waits, |block| node.read(block));
        let (answer, _) = tokio::join!(ended(read), async {
            assert_eq!(node.asks.get(), 1);
            driver.socket_event(the_head_is(75));
            driver.socket_event(the_head_is(76));
            turns().await;
            assert_eq!(node.asks.get(), 1, "asked for a block below its own");
            node.at.set(77);
            driver.socket_event(the_head_is(77));
        });
        assert_eq!((answer.block.unwrap().number, node.asks.get()), (77, 2));
        assert_eq!(
            the_reads_told(&mut driver),
            (1, vec![("shop".to_string(), 77, Some(77))])
        );
        assert!(driver.behind.is_empty());
    }

    /// The driver's event socket is the test's from here on: what the
    /// driver sends on it, the test receives.
    fn a_played_socket(driver: &mut Driver) -> mpsc::UnboundedReceiver<events::Command> {
        let (commands, sent) = mpsc::unbounded_channel();
        driver.socket = Some(commands);
        sent
    }

    /// What the driver sent on the played socket since it was last asked.
    fn sent_on(socket: &mut mpsc::UnboundedReceiver<events::Command>) -> Vec<String> {
        let mut sent = Vec::new();
        while let Ok(command) = socket.try_recv() {
            sent.push(match command {
                events::Command::Subscribe { sub, .. } => format!("subscribe {sub}"),
                events::Command::Unsubscribe { sub } => format!("unsubscribe {sub}"),
            });
        }
        sent
    }

    /// The node's answer to the subscription `sub`, as of `block`.
    fn answered_as_of(sub: u32, block: u32) -> events::Event {
        events::Event::Answer {
            sub,
            block,
            status: 200,
            body: b"what the service answered".to_vec(),
        }
    }

    /// A driver whose session's last transaction is in block 77, whose
    /// event socket is played and has said `head`, and whose plugin has
    /// subscribed (its request 1, the socket's subscription 1).
    fn a_subscriber_after_block_77(
        name: &str,
        head: u32,
    ) -> (
        Driver,
        Fake,
        mpsc::UnboundedReceiver<events::Command>,
        OwnHome,
    ) {
        let (mut driver, plugin, home) = a_driver(name, false);
        let mut socket = a_played_socket(&mut driver);
        driver.last_applied = Some(LastApplied {
            block: Stamp {
                number: 77,
                id: String::new(),
            },
        });
        driver.socket_event(events::Event::State(Connection::Live));
        driver.socket_event(the_head_is(head));
        let query = (host::Query::pql(vec![1, 2, 3]),);
        asks_host(&mut driver, &plugin, "shop", None, 1, "subscribe", &query);
        assert_eq!(sent_on(&mut socket), ["subscribe 1"]);
        (driver, plugin, socket, home)
    }

    /// The blocks of the updates the plugin was sent for its request 1.
    fn updates_of(plugin: &Fake) -> Vec<u32> {
        plugin
            .replies(1)
            .iter()
            .map(|(method, body)| {
                assert_eq!(method, NEXT);
                psio::from_pssz::<host::Update>(body).unwrap().block
            })
            .collect()
    }

    /// THE ORDINARY CASE FOR A SUBSCRIPTION: the session's transaction is
    /// in block 77 and the node answers the subscription as of block 76.
    /// Nothing of that answer is given; the node is let go of; and the
    /// subscription is asked for ONCE more when the socket says block 77
    /// (not for a head below it, and not again for a later one). That
    /// answer is the plugin's.
    ///
    /// FAULTS CAUGHT: asked again on a clock and not for the block (in a
    /// runtime that is never run a clock never comes, and then the head
    /// asks nothing); not asked when the block is said; asked for any
    /// head; asked again with every later head; the node not let go of.
    #[test]
    fn a_subscription_answered_one_block_early_is_asked_for_once_more_when_the_socket_says_its_block(
    ) {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, mut socket, _home) = a_subscriber_after_block_77("early-sub", 76);
        driver.socket_event(answered_as_of(1, 76));
        driver.settle();
        assert_eq!(sent_on(&mut socket), ["unsubscribe 1"]);
        assert!(updates_of(&plugin).is_empty(), "the early answer was given");
        assert!(driver.rx.try_recv().is_err(), "something is due already");
        driver.socket_event(the_head_is(76));
        assert!(sent_on(&mut socket).is_empty(), "asked for a head below");
        driver.socket_event(the_head_is(77));
        assert_eq!(sent_on(&mut socket), ["subscribe 1"]);
        driver.socket_event(the_head_is(78));
        assert!(sent_on(&mut socket).is_empty(), "asked a third time");
        driver.socket_event(answered_as_of(1, 78));
        driver.settle();
        assert_eq!(updates_of(&plugin), [78]);
        assert!(sent_on(&mut socket).is_empty());
    }

    /// The socket said block 77 before the answer of block 76 came: the
    /// subscription is asked for once more at once.
    ///
    /// FAULT CAUGHT: it waits for a head that was said already.
    #[test]
    fn a_subscription_answered_early_after_its_block_was_said_is_asked_for_once_more_at_once() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, mut socket, _home) = a_subscriber_after_block_77("early-said", 77);
        driver.socket_event(answered_as_of(1, 76));
        assert_eq!(sent_on(&mut socket), ["unsubscribe 1"]);
        let due = driver.rx.try_recv().ok().expect("nothing is due");
        assert!(matches!(due, Msg::Subscribe(_)));
        driver.handle(due);
        assert_eq!(sent_on(&mut socket), ["subscribe 1"]);
        assert!(updates_of(&plugin).is_empty());
    }

    /// NOTHING IS ASKED ON A CLOCK, AND NOTHING A THIRD TIME. In a second
    /// and a fifth after the early answer the driver's step is ended by
    /// nothing and the node is asked nothing. (Time has to pass to see
    /// that nothing happens in it.) The one more answer is early too: it
    /// is given as it is, the subscription stays, and no later head asks
    /// again.
    ///
    /// FAULTS CAUGHT: the 300 ms timer back in its place; asked for as
    /// long as the answer is early.
    #[tokio::test]
    async fn a_subscription_answered_early_is_asked_for_on_no_clock_and_no_third_time() {
        let (mut driver, plugin, mut socket, _home) =
            a_subscriber_after_block_77("early-clock", 76);
        driver.socket_event(answered_as_of(1, 76));
        assert_eq!(sent_on(&mut socket), ["unsubscribe 1"]);
        let came = driver.step(Duration::from_millis(1200)).await;
        assert!(
            !came,
            "something came for the driver while the socket said nothing"
        );
        assert!(sent_on(&mut socket).is_empty(), "asked again on a clock");
        driver.socket_event(the_head_is(77));
        assert_eq!(sent_on(&mut socket), ["subscribe 1"]);
        driver.socket_event(answered_as_of(1, 76));
        driver.settle();
        assert_eq!(updates_of(&plugin), [76], "given as it is");
        assert!(sent_on(&mut socket).is_empty(), "a third ask, or let go of");
        driver.socket_event(the_head_is(78));
        assert!(sent_on(&mut socket).is_empty());
    }

    /// THE SOCKET IS LOST WHILE A SUBSCRIPTION WAITS FOR ITS BLOCK: it is
    /// over as every other is, with the reason (the plugin asks again),
    /// and the connection that comes asks nothing for it.
    ///
    /// FAULT CAUGHT: it is kept, waiting, and its plugin never hears.
    #[test]
    fn a_subscription_that_waits_for_its_block_ends_with_the_socket() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, mut socket, _home) = a_subscriber_after_block_77("early-gone", 76);
        driver.socket_event(answered_as_of(1, 76));
        assert_eq!(sent_on(&mut socket), ["unsubscribe 1"]);
        driver.socket_event(the_socket_is_lost());
        driver.settle();
        assert!(driver.subs.is_empty());
        let why = refusal(&plugin, 1);
        assert_eq!(psibase_client_plugin::failure_parts(&why).0, kind::LOST);
        assert!(why.contains("the connection dropped"), "{why}");
        driver.socket_event(events::Event::State(Connection::Live));
        driver.socket_event(the_head_is(77));
        assert!(sent_on(&mut socket).is_empty());
    }

    /// A SUBSCRIPTION'S WAIT IS BOUNDED IN BLOCKS TOO. Its answer was of
    /// block 76 where 77 is due, and the socket, at block 74, says three
    /// blocks of which none is 77 (75, 76, and 76 again: another
    /// branch's). With the THIRD the subscription is asked for once more,
    /// not before and on no clock; that answer is the plugin's, early as
    /// it is; and nothing is asked after it.
    ///
    /// FAULTS CAUGHT: the bound one block short, or one block long.
    #[test]
    fn a_subscription_that_waits_is_asked_for_once_more_when_the_socket_has_said_three_blocks() {
        let runtime = never_run();
        let _entered = runtime.enter();
        let (mut driver, plugin, mut socket, _home) = a_subscriber_after_block_77("bound-sub", 74);
        driver.socket_event(answered_as_of(1, 76));
        driver.settle();
        assert_eq!(sent_on(&mut socket), ["unsubscribe 1"]);
        for (said, head) in [(1, 75), (2, 76)] {
            driver.socket_event(the_head_is(head));
            assert!(
                sent_on(&mut socket).is_empty(),
                "asked for after {said} blocks"
            );
        }
        driver.socket_event(the_head_is(76));
        assert_eq!(
            sent_on(&mut socket),
            ["subscribe 1"],
            "with the third block"
        );
        driver.socket_event(answered_as_of(1, 76));
        driver.settle();
        assert_eq!(updates_of(&plugin), [76], "given as it is");
        driver.socket_event(the_head_is(76));
        driver.socket_event(the_head_is(77));
        assert!(sent_on(&mut socket).is_empty(), "asked a third time");
    }

    /// A SUBSCRIPTION'S ANSWER TOO FAR BELOW ITS BLOCK IS GIVEN AS IT IS,
    /// at once: the node is not let go of and nothing waits. Too far is
    /// more than 3 blocks, by the socket's head, and where the socket has
    /// said none on its connection by the answer's own block.
    ///
    /// FAULTS CAUGHT: the far answer held back; an answer with no word
    /// of the socket never too far.
    #[test]
    fn a_subscription_answered_more_than_three_blocks_short_is_given_that_answer_at_once() {
        let runtime = never_run();
        let _entered = runtime.enter();
        // By the socket's head, 4 below.
        let (mut driver, plugin, mut socket, _home) = a_subscriber_after_block_77("far-sub", 73);
        driver.socket_event(answered_as_of(1, 76));
        driver.settle();
        assert!(sent_on(&mut socket).is_empty(), "let go of, or asked again");
        assert_eq!(updates_of(&plugin), [76], "given as it is");
        // A connection that has said no block: by the answer's own.
        let (mut driver, plugin, mut socket, _home) =
            a_subscriber_after_block_77("far-sub-stamp", 76);
        driver.socket_event(events::Event::State(Connection::Connecting));
        driver.socket_event(events::Event::State(Connection::Live));
        driver.socket_event(answered_as_of(1, 73));
        driver.settle();
        assert!(sent_on(&mut socket).is_empty(), "let go of, or asked again");
        assert_eq!(updates_of(&plugin), [73], "given as it is");
    }

    // -----------------------------------------------------------------
    // A plugin that was upgraded on the network (issue 2717)

    use crate::apps::tests::{plugin_asked, Ask};
    use crate::site_changed::tests::{files_say, sites_say};

    const PLUGIN: &str = "/client/client-plugin.wasm";

    /// One of the files an app's site may have for a module: 1 and 2
    /// start, 3 is of a contract this client does not run.
    pub(crate) fn file(version: u8) -> Vec<u8> {
        crate::wasm::tests::module(Some(version))
    }

    /// alice's driver with terminal 1, on which `shop`'s view is open.
    /// `shop`'s client plugin was started from the file its site has
    /// under the tag "v1", which came in an answer of block 40. With it:
    /// the node, for the apps' sites. (No event connection yet:
    /// `hears_from`.)
    pub(crate) fn shop_runs(name: &str) -> (Driver, Sites, OwnHome) {
        let sites = Sites::default();
        sites.has("shop", PLUGIN, &file(1), Some("v1"));
        sites.has("shop", "/cli/cli.wasm", &file(1), Some("view"));
        sites.at(40);
        let (mut driver, _plugin, home) = a_driver_at(name, true, "alice", "shop", sites.clone());
        driver.apps.plugin("shop").unwrap();
        assert_eq!(sites.asked(), [plugin_asked("shop", None, 0)]);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, "shop", Box::new(Fake::default()));
        driver.terminal(1).open_apps = vec!["shop".to_string()];
        driver.settle();
        (driver, sites, home)
    }

    /// The event socket answered its first request on a connection: both
    /// services that tell of changed sites are heard from `block` on.
    pub(crate) fn hears_from(driver: &mut Driver, block: u32) {
        driver.socket_event(events::Event::State(Connection::Live));
        for listener in &crate::site_changed::LISTENERS {
            driver.socket_event(events::Event::Heard {
                service: listener.service,
                from: Some(block),
            });
        }
    }

    /// The node told, in `block`, the event `body`.
    pub(crate) fn node_told(driver: &mut Driver, block: u32, body: Vec<u8>) {
        driver.socket_event(events::Event::Listened { block, body });
    }

    /// Hands the driver what its requests for the apps' files came to
    /// (they are made on threads of their own), until none is open.
    pub(crate) fn files_answered(driver: &mut Driver) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !driver.asking.is_empty() {
            match driver.rx.try_recv() {
                Ok(msg) => driver.handle(msg),
                Err(_) => {
                    assert!(Instant::now() < deadline, "no answer came");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        driver.settle();
    }

    /// A view of `app` is entered: what the node was asked for it, in
    /// the order of the apps' names.
    fn entering(driver: &mut Driver, sites: &Sites, app: &str) -> Vec<Ask> {
        driver.entered(app);
        files_answered(driver);
        let mut asked = sites.asked();
        asked.sort();
        asked
    }

    /// AN EVENT FOR AN APP THAT DOES NOT RUN HERE IS READ AND DROPPED:
    /// every terminal that listens is told of every changed site on the
    /// network, and anybody can cause such an event. So is one for a file
    /// that is not the plugin's, and bytes that are no event. Nothing is
    /// kept, and nothing is asked when a view is entered.
    #[test]
    fn an_event_for_an_app_that_does_not_run_here_or_for_another_file_marks_nothing() {
        let (mut driver, sites, _home) = shop_runs("site-not-mine");
        hears_from(&mut driver, 30);
        let events = [
            files_say("mall"),
            sites_say("mall", PLUGIN),
            sites_say("mall", ""),
            sites_say("shop", "/index.html"),
            sites_say("shop", "/cli/cli.wasm"),
            b"no event".to_vec(),
        ];
        for body in events {
            node_told(&mut driver, 57, body);
        }
        assert!(driver.sites_changed.is_empty());
        driver.entered("shop");
        assert!(driver.asking.is_empty());
        assert_eq!(sites.asked(), []);
    }

    /// AN EVENT FOR AN APP THAT RUNS HERE ONLY MARKS IT: nothing is
    /// fetched on an event. WHEN A VIEW OF IT IS NEXT ENTERED its plugin
    /// file is asked for ONCE, with the tag of the file that runs and the
    /// block of the last event. THE SAME FILE: the plugin that runs keeps
    /// running, no view is started again, and the mark is gone.
    #[test]
    fn an_event_for_a_running_app_asks_nothing_until_a_view_is_entered_and_then_once() {
        let (mut driver, sites, _home) = shop_runs("site-marked");
        hears_from(&mut driver, 30);
        let instance = driver.broker.instance_of("shop");
        node_told(&mut driver, 57, files_say("shop"));
        node_told(&mut driver, 55, sites_say("shop", ""));
        driver.settle();
        assert!(driver.asking.is_empty(), "nothing is fetched on an event");
        assert_eq!(sites.asked(), []);

        // Entered, and entered again before the node answered.
        driver.entered("shop");
        driver.entered("shop");
        files_answered(&mut driver);
        // (A second request would have been made by now.)
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(sites.asked(), [plugin_asked("shop", Some("v1"), 57)]);
        assert!(driver.rx.try_recv().is_err());

        assert_eq!(driver.broker.instance_of("shop"), instance);
        assert!(driver.term(1).restarted.is_empty());
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        // An event it has had already (the node may give one twice)
        // marks nothing; a later one does.
        node_told(&mut driver, 57, files_say("shop"));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        node_told(&mut driver, 61, sites_say("shop", PLUGIN));
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v1"), 61)]
        );
    }

    /// THE SAME BYTES UNDER A NEW TAG (the app's site was stored again
    /// with the file it had): the whole file comes, it is still the file
    /// that runs, and nothing is started again. THE TAG HELD IS REPLACED:
    /// the next ask names the new one, and the node says "not modified"
    /// to it again. (With the old tag held, every ask from then on would
    /// be answered with the whole file.)
    #[test]
    fn the_same_bytes_under_a_new_tag_start_nothing_and_the_new_tag_is_asked_with_from_then_on() {
        let (mut driver, sites, _home) = shop_runs("site-new-tag");
        hears_from(&mut driver, 30);
        let instance = driver.broker.instance_of("shop");
        let held = |driver: &Driver| {
            let running = driver.apps.running("shop").unwrap();
            (running.etag, running.as_of)
        };
        sites.has("shop", PLUGIN, &file(1), Some("v1b"));
        sites.at(58);
        node_told(&mut driver, 57, sites_say("shop", PLUGIN));
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v1"), 57)]
        );
        assert_eq!(driver.broker.instance_of("shop"), instance);
        assert!(driver.term(1).restarted.is_empty());
        assert_eq!(held(&driver), (Some("v1b".to_string()), 58));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);

        // The next event marks it, and it is asked for under the new tag.
        // The node says "not modified": such an answer names no block, so
        // the file is known as of the event's block (63) and not as of
        // the block a whole file would have come with (70).
        sites.at(70);
        node_told(&mut driver, 63, files_say("shop"));
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v1b"), 63)]
        );
        assert_eq!(held(&driver), (Some("v1b".to_string()), 63));
        assert_eq!(driver.broker.instance_of("shop"), instance);
        assert!(driver.term(1).restarted.is_empty());
    }

    /// ANOTHER FILE: a plugin is started from it in the place of the one
    /// that runs, the views of the app are to be started again, and what
    /// is asked about from then on is the new file.
    #[test]
    fn another_file_is_started_in_the_place_of_the_plugin_that_runs_and_its_views_again() {
        let (mut driver, sites, _home) = shop_runs("site-another");
        hears_from(&mut driver, 30);
        let instance = driver.broker.instance_of("shop");
        sites.has("shop", PLUGIN, &file(2), Some("v2"));
        sites.at(58);
        node_told(&mut driver, 57, sites_say("shop", PLUGIN));
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v1"), 57)]
        );
        assert_ne!(driver.broker.instance_of("shop"), instance);
        assert_eq!(driver.term(1).restarted, ["shop".to_string()]);
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        node_told(&mut driver, 63, files_say("shop"));
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v2"), 63)]
        );
    }

    /// WHAT THE TERMINAL COULD NOT HEAR IT DOES NOT ASSUME: with no event
    /// connection, after a connection dropped, after a gap in what the
    /// node sent and after a fork switch, every plugin that runs counts
    /// as marked.
    #[test]
    fn what_the_terminal_could_not_hear_marks_every_running_app() {
        let (mut driver, sites, _home) = shop_runs("site-unheard");
        let v1 = |at_least: u32| [plugin_asked("shop", Some("v1"), at_least)];
        // NO EVENT CONNECTION (no plugin subscribed yet): asked at every
        // entry, for nothing would tell.
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        // A connection, which hears from block 45: the file was of block
        // 40. Asked once, of block 45 at least; then it is known.
        hears_from(&mut driver, 45);
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(45));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);

        // THE CONNECTION DROPPED: as with none.
        let dropped = Connection::Reconnecting("the connection dropped".to_string());
        driver.socket_event(events::Event::State(dropped.clone()));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        // The next one is to a node that is at an earlier block (another
        // branch, or a node behind): what was known of block 45 is not
        // known of this one.
        hears_from(&mut driver, 39);
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(39));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);

        // A GAP: the node stopped sending for one of the two services.
        driver.socket_event(events::Event::Heard {
            service: psibase::services::sites::SERVICE,
            from: None,
        });
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(0));
        driver.socket_event(events::Event::State(dropped));
        hears_from(&mut driver, 70);
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(70));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);

        // A FORK SWITCH, to a branch whose head is an earlier block: the
        // file was known as of a block of the branch that is gone.
        driver.socket_event(events::Event::Reset);
        for listener in &crate::site_changed::LISTENERS {
            driver.socket_event(events::Event::Heard {
                service: listener.service,
                from: Some(66),
            });
        }
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(66));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
    }

    /// WHOSE ENTRY ASKS FOR WHICH PLUGIN. The app's own, at the entry of
    /// its view. A plugin with NO VIEW on any terminal (one another app's
    /// plugin addressed) at the entry of any view: it has none of its
    /// own to be entered. One whose view is open on some terminal is left
    /// to that view's entry.
    #[test]
    fn a_plugin_with_no_view_is_asked_for_at_any_entry_and_one_with_a_view_at_its_own() {
        let (mut driver, sites, _home) = shop_runs("site-whose");
        for app in ["mall", "bank"] {
            sites.has(app, PLUGIN, &file(1), Some(app));
            assert!(driver.broker.add_plugin(app, Box::new(Fake::default())));
            driver.apps.plugin(app).unwrap();
        }
        sites.asked();
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(2, "bank", Box::new(Fake::default()));
        driver.terminal(2).open_apps = vec!["bank".to_string()];
        hears_from(&mut driver, 30);
        for app in ["shop", "mall", "bank"] {
            node_told(&mut driver, 57, files_say(app));
        }
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [
                plugin_asked("mall", Some("mall"), 57),
                plugin_asked("shop", Some("v1"), 57)
            ]
        );
        assert_eq!(
            entering(&mut driver, &sites, "bank"),
            [plugin_asked("bank", Some("bank"), 57)]
        );
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
    }

    /// WHAT SETTLES NOTHING: an answer that was asked for before a fork
    /// switch (it was of the branch that is gone), a node that could not
    /// be asked, and another file that does not start. The plugin that
    /// runs keeps running, and the next view that is entered asks again.
    #[test]
    fn an_answer_from_before_a_fork_switch_and_no_answer_and_a_file_that_does_not_start_settle_nothing(
    ) {
        let (mut driver, sites, _home) = shop_runs("site-unsettled");
        hears_from(&mut driver, 30);
        let instance = driver.broker.instance_of("shop");
        let v1 = |at_least: u32| [plugin_asked("shop", Some("v1"), at_least)];

        // Asked as of block 57; the chain switches to a branch at block
        // 50 before the answer ("the same file") is handled.
        node_told(&mut driver, 57, files_say("shop"));
        driver.entered("shop");
        driver.socket_event(events::Event::Reset);
        for listener in &crate::site_changed::LISTENERS {
            driver.socket_event(events::Event::Heard {
                service: listener.service,
                from: Some(50),
            });
        }
        files_answered(&mut driver);
        assert_eq!(sites.asked(), v1(57));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(50));
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        // (And "the same file" was said of this branch's block 50, not of
        // the 57 the other had reached: a change in its block 53 counts.)
        node_told(&mut driver, 53, files_say("shop"));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(53));

        // The node cannot be reached.
        sites.down(true);
        node_told(&mut driver, 61, files_say("shop"));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(61));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(61));
        sites.down(false);

        // Another file, of a contract this client does not run.
        sites.has("shop", PLUGIN, &file(3), Some("v3"));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(61));
        assert_eq!(entering(&mut driver, &sites, "shop"), v1(61));

        assert_eq!(driver.broker.instance_of("shop"), instance);
        assert!(driver.term(1).restarted.is_empty());
    }

    /// A PLUGIN OF A `--dev` DIRECTORY is a file on disk, and nothing
    /// tells of one: it is read again at every entry, and the node is
    /// asked nothing for it.
    #[test]
    fn a_dev_directorys_plugin_is_read_again_at_every_entry_and_the_node_is_asked_nothing() {
        let sites = Sites::default();
        let (mut driver, _plugin, home) =
            a_driver_at("site-dev", true, "alice", "shop", sites.clone());
        let dir = home.0.join("dev-shop");
        std::fs::create_dir_all(dir.join("client")).unwrap();
        let on_disk = dir.join(crate::apps::PLUGIN_FILE);
        std::fs::write(&on_disk, file(1)).unwrap();
        driver.apps.dev.insert("shop".to_string(), dir);
        driver.apps.plugin("shop").unwrap();
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        driver.open_view(1, "shop", Box::new(Fake::default()));
        driver.terminal(1).open_apps = vec!["shop".to_string()];
        hears_from(&mut driver, 30);
        let instance = driver.broker.instance_of("shop");

        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        assert_eq!(driver.broker.instance_of("shop"), instance);
        std::fs::write(&on_disk, file(2)).unwrap();
        assert_eq!(entering(&mut driver, &sites, "shop"), []);
        assert_ne!(driver.broker.instance_of("shop"), instance);
        assert_eq!(driver.term(1).restarted, ["shop".to_string()]);
    }

    /// NOTHING IS ASKED ON A CLOCK. With nothing marked the node is asked
    /// nothing, however long the driver runs; and a mark asks nothing
    /// either until a view is entered. (The check that was made from time
    /// to time, `$CLPSI_MODULE_CHECK_MS`, is gone.)
    #[tokio::test]
    async fn as_time_passes_the_node_is_asked_for_no_file_marked_or_not() {
        let (mut driver, sites, _home) = shop_runs("site-quiet");
        hears_from(&mut driver, 30);
        async fn runs_for(driver: &mut Driver, ms: u64) {
            let until = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < until {
                driver.step(Duration::from_millis(40)).await;
            }
        }
        runs_for(&mut driver, 700).await;
        assert_eq!(sites.asked(), []);
        node_told(&mut driver, 57, files_say("shop"));
        runs_for(&mut driver, 300).await;
        assert_eq!(sites.asked(), []);
        // (The mark is there: the entry asks.)
        assert_eq!(
            entering(&mut driver, &sites, "shop"),
            [plugin_asked("shop", Some("v1"), 57)]
        );
    }

    /// ONLY AN ACCOUNT'S SESSION LISTENS FOR CHANGED SITES: a node that
    /// asks who is asking closes the socket of a guest that asks for a
    /// service's events.
    #[test]
    fn only_an_accounts_session_listens_for_changed_sites() {
        let (mut driver, _sites, _home) = shop_runs("site-guest");
        assert_eq!(driver.own_listeners(), []);
        driver.node.token = Some("a-token".to_string());
        assert_eq!(driver.own_listeners(), crate::site_changed::LISTENERS);
        driver.user = String::new();
        assert_eq!(driver.own_listeners(), []);
    }
}
