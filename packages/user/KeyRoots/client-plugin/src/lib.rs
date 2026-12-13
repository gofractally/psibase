//! The key roots directory's client plugin: `key-roots`'s
//! `/client/client-plugin.wasm`.
//!
//! For any app's plugin: what to seal to for an account in an app
//! (`key_of`), and, until the roots are removed, what the directory says
//! of some account names (`roots_of`). It asks its own service (the query
//! is answered to any signed-in account). It keeps ONE thing on the
//! device: the published key it has used for an account, so that a key
//! that changes is shown to the person and not adopted (`review_key`). What an
//! app makes of an entry (the peer's key in the app, a note sealed to it)
//! is pure code in the interface crate; the private half is the host's
//! (`host::app_decap`, `host::app_sign`: the vault does it).

pub use key_roots_client_api as api;

use api::{key_state, state, AccountRead, ApiHandler, Changed, Entry, KeyOf, Remembered, RememberedApp};
use psibase_client_plugin::page::Page;
use psibase_client_plugin::table::Table;
use psibase_client_plugin::{host, kind, Error, Result};

struct KeyRoots;

/// The query for these names. A name is checked to be one before it is
/// written into the text.
pub fn query_text(accounts: &[String]) -> Result<String> {
    if accounts.len() > api::MAX_ACCOUNTS {
        return Err(Error::new(format!("at most {} accounts", api::MAX_ACCOUNTS)));
    }
    let mut names = Vec::with_capacity(accounts.len());
    for name in accounts {
        if api::number_of(name).is_none() {
            return Err(Error::new(format!("{name:?} is not an account name")));
        }
        names.push(format!("\"{name}\""));
    }
    Ok(format!("query {{ rootsOf(accounts: [{}]) {{ account state roots {{ version suite encRoot sigRoot }} }} }}", names.join(", ")))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok()).collect()
}

/// The entries of an answer, which must be about exactly `accounts`, in
/// order. An answer that is anything else is an error: nothing is guessed.
pub fn read_answer(accounts: &[String], answer: &str) -> Result<Vec<Entry>> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value.get("errors").and_then(|errors| errors.as_array()).filter(|errors| !errors.is_empty()) {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") { Error::of(kind::NOT_SIGNED_IN, text) } else { bad(text) });
    }
    let rows = value["data"]["rootsOf"].as_array().ok_or_else(|| bad("rootsOf is not a list"))?;
    if rows.len() != accounts.len() {
        return Err(bad("not the accounts that were asked about"));
    }
    let mut entries = Vec::with_capacity(rows.len());
    for (row, asked) in rows.iter().zip(accounts) {
        if row["account"].as_str() != Some(asked) {
            return Err(bad("not the accounts that were asked about"));
        }
        let roots = &row["roots"];
        let entry = match (row["state"].as_str(), roots.is_null()) {
            (Some("roots"), false) => {
                let number = |name: &str| roots[name].as_u64().ok_or_else(|| bad("a number is missing"));
                let root = |name: &str| roots[name].as_str().and_then(unhex).filter(|bytes| bytes.len() == api::keys::XPUB_LEN).ok_or_else(|| bad("a root is not 65 bytes"));
                Entry {
                    account: asked.clone(),
                    state: state::ROOTS,
                    version: u32::try_from(number("version")?).map_err(|_| bad("a version is not one"))?,
                    suite: u8::try_from(number("suite")?).map_err(|_| bad("a suite is not one"))?,
                    enc_root: root("encRoot")?,
                    sig_root: root("sigRoot")?,
                }
            }
            (Some("no-roots"), true) => Entry { account: asked.clone(), state: state::NO_ROOTS, ..Entry::default() },
            (Some("no-account"), true) => Entry { account: asked.clone(), state: state::NO_ACCOUNT, ..Entry::default() },
            _ => return Err(bad("a state that is not one")),
        };
        entries.push(entry);
    }
    Ok(entries)
}

/// The query for an account's published keys as `app` reads them. The
/// names are checked to be names before they are written into the text.
pub fn account_query(account: &str, app: &str) -> Result<String> {
    if api::number_of(account).is_none() {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    if api::number_of(app).is_none() {
        return Err(Error::new(format!("{app:?} is not an app's name")));
    }
    Ok(format!("query {{ keysOf(accounts: [\"{account}\"], app: \"{app}\") {{ account state kind key firstContact }} }}"))
}

/// What an answer to [`account_query`] says, which must be one entry
/// about `account`. Anything else is an error: nothing is guessed.
/// (The directory's suite is the one there is: it writes no other.)
pub fn read_account(account: &str, answer: &str, block: u32) -> Result<AccountRead> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value.get("errors").and_then(|errors| errors.as_array()).filter(|errors| !errors.is_empty()) {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") { Error::of(kind::NOT_SIGNED_IN, text) } else { bad(text) });
    }
    let rows = value["data"]["keysOf"].as_array().filter(|rows| rows.len() == 1).ok_or_else(|| bad("not one entry"))?;
    let row = &rows[0];
    if row["account"].as_str() != Some(account) {
        return Err(bad("not the account that was asked about"));
    }
    let hex = |name: &str| row[name].as_str().and_then(unhex).ok_or_else(|| bad("a key is missing"));
    let (first, key) = (hex("firstContact")?, hex("key")?);
    let kind = row["kind"].as_u64().and_then(|kind| u8::try_from(kind).ok()).ok_or_else(|| bad("a kind is not one"))?;
    if !first.is_empty() && first.len() != api::keys::XPUB_LEN {
        return Err(bad("a key is not 65 bytes"));
    }
    let published = |kind: u8, key: Vec<u8>| AccountRead { state: key_state::KEY, suite: api::keys::APP_KEYS_SUITE, first_contact: first.clone(), kind, key, block };
    match (row["state"].as_str(), first.is_empty(), kind, key.len()) {
        // The app's row, of a kind and its length.
        (Some("key"), false, 1, 33) | (Some("key"), false, 2, 65) => Ok(published(kind, key)),
        // (An app's row of an account with NO row of its own: the account's row is the root, and there is none.)
        (Some("key"), true, 1, 33) | (Some("key"), true, 2, 65) => Ok(AccountRead { state: key_state::NO_KEYS, block, ..AccountRead::default() }),
        (Some("first-contact"), false, 0, 0) => Ok(published(0, Vec::new())),
        (Some("no-keys"), true, 0, 0) => Ok(AccountRead { state: key_state::NO_KEYS, block, ..AccountRead::default() }),
        (Some("no-account"), true, 0, 0) => Ok(AccountRead { state: key_state::NO_ACCOUNT, block, ..AccountRead::default() }),
        _ => Err(bad("a state that is not one")),
    }
}

/// The directory's word on `account` now, with the block it was read at.
async fn account_now(account: &str, app: &str) -> Result<AccountRead> {
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let read = host::read(account_query(account, app)?).await?;
    let text = String::from_utf8(read.body).map_err(|_| Error::new("the service's answer is not text"))?;
    read_account(account, &text, read.block.map_or(0, |stamp| stamp.number))
}

/// The question a person is asked about a changed key (`app` empty: the
/// account's own). THE FIRST CHOICE IS THE ONE THAT CHANGES NOTHING: a
/// client that answers for an absent person answers the first.
pub fn changed_question(account: &str, app: &str, was: &[u8], now: &[u8]) -> host::Question {
    let whose = if app.is_empty() { format!("{account}'s key") } else { format!("{account}'s key in {app}") };
    host::Question {
        title: format!("{whose} has changed"),
        text: format!(
            "{whose} has changed since you last wrote to them. This happens when they start again with another passkey; it also happens when someone else controls their account.\n\nBefore: {}\nNow:    {}",
            api::fingerprint(was),
            api::fingerprint(now)
        ),
        choices: vec!["Do not use the new key".into(), "Use the new key".into()],
    }
}

/// Whether the request being served came from the directory's OWN VIEW (the dock opens one for the account's
/// panel): what an app's plugin, or another app's view, is never.
pub fn is_own_view(sender: &str) -> bool {
    sender == format!("{}/view", api::SERVICE)
}

fn own_view() -> Result<()> {
    if is_own_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new("only the account's own panel reviews changed keys"))
    }
}

/// The answer from what the chain says and what the two tables hold, and
/// the rows to remember.
fn decided(account: &str, app: &str, read: &AccountRead, held: Option<&Remembered>, held_app: Option<&RememberedApp>) -> Result<(KeyOf, Option<Remembered>, Option<RememberedApp>)> {
    let no = |why: api::NoKeys| Error::new(format!("{account}'s published key: {why}"));
    let (base, remember) = api::decide(account, app, read, held).map_err(no)?;
    let (answer, remember_app) = api::decide_app(base, read, held_app).map_err(no)?;
    Ok((answer, remember, remember_app))
}

impl ApiHandler for KeyRoots {
    async fn key_of(&self, account: String, app: String) -> Result<KeyOf> {
        let read = account_now(&account, &app).await?;
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let key = (account.clone(), app.clone());
        let (answer, remember, remember_app) = decided(&account, &app, &read, accounts.get(&account).await?.as_ref(), apps.get(&key).await?.as_ref())?;
        // (Only where nothing was remembered: another task that remembered one meanwhile is not written over,
        // and the answer is made again from what it wrote.)
        let mut again = false;
        if let Some(row) = remember {
            again |= !accounts.put_if(&row, None).await?;
        }
        if let Some(row) = remember_app {
            again |= !apps.put_if(&row, None).await?;
        }
        if again {
            return Ok(decided(&account, &app, &read, accounts.get(&account).await?.as_ref(), apps.get(&key).await?.as_ref())?.0);
        }
        Ok(answer)
    }

    async fn review_key(&self, account: String, app: String) -> Result<bool> {
        let read = account_now(&account, &app).await?;
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let key = (account.clone(), app.clone());
        let (held, held_app) = (accounts.get(&account).await?, apps.get(&key).await?);
        let (answer, _, _) = decided(&account, &app, &read, held.as_ref(), held_app.as_ref())?;
        if answer.state != key_state::CHANGED {
            return Ok(false);
        }
        // (Over the very row the person was shown the fingerprint of, or not at all.)
        match (answer.changed, held, held_app) {
            (1, Some(held), _) => {
                let Some(row) = api::adopted(&account, &read) else { return Ok(false) };
                Ok(host::ask(changed_question(&account, "", &held.first_contact, &read.first_contact)).await? == 1 && accounts.put_if(&row, Some(&held)).await?)
            }
            (2, _, Some(held)) => {
                let Some(row) = api::adopted_app(&account, &app, &read) else { return Ok(false) };
                Ok(host::ask(changed_question(&account, &app, &held.key, &read.key)).await? == 1 && apps.put_if(&row, Some(&held)).await?)
            }
            _ => Ok(false),
        }
    }

    async fn changed_keys(&self) -> Result<Vec<Changed>> {
        own_view()?;
        let mut found = Vec::new();
        let accounts = Table::<Remembered>::new().range(Page::first(api::MAX_REVIEWED as u32)).await?;
        for held in accounts.edges.iter().map(|edge| &edge.node) {
            // (An account that cannot be read now is left out: nothing is said of it, and nothing changes.)
            let Ok(read) = account_now(&held.account, api::SERVICE).await else { continue };
            if let Ok((answer, _)) = api::decide(&held.account, api::SERVICE, &read, Some(held)) {
                if answer.state == key_state::CHANGED {
                    found.push(Changed { account: held.account.clone(), app: String::new(), was: api::fingerprint(&held.first_contact), now: api::fingerprint(&read.first_contact) });
                }
            }
        }
        let apps = Table::<RememberedApp>::new().range(Page::first(api::MAX_REVIEWED as u32)).await?;
        for held in apps.edges.iter().map(|edge| &edge.node) {
            // (One whose account's own key changed is said once, above.)
            if found.iter().any(|said| said.account == held.account && said.app.is_empty()) {
                continue;
            }
            let Ok(read) = account_now(&held.account, &held.app).await else { continue };
            let account = Table::<Remembered>::new().get(&held.account).await?;
            if let Ok((answer, _, _)) = decided(&held.account, &held.app, &read, account.as_ref(), Some(held)) {
                if answer.state == key_state::CHANGED && answer.changed == 2 {
                    found.push(Changed { account: held.account.clone(), app: held.app.clone(), was: api::fingerprint(&held.key), now: api::fingerprint(&read.key) });
                }
            }
        }
        Ok(found)
    }

    async fn adopt_key(&self, account: String, app: String, now: String) -> Result<bool> {
        own_view()?;
        if app.is_empty() {
            let Some(held) = Table::<Remembered>::new().get(&account).await? else { return Ok(false) };
            let read = account_now(&account, api::SERVICE).await?;
            let Some(row) = api::adopted(&account, &read).filter(|row| row.first_contact != held.first_contact && api::fingerprint(&row.first_contact) == now) else { return Ok(false) };
            return Table::<Remembered>::new().put_if(&row, Some(&held)).await;
        }
        let Some(held) = Table::<RememberedApp>::new().get(&(account.clone(), app.clone())).await? else { return Ok(false) };
        let read = account_now(&account, &app).await?;
        let Some(row) = api::adopted_app(&account, &app, &read).filter(|row| (row.kind, &row.key) != (held.kind, &held.key) && api::fingerprint(&row.key) == now) else { return Ok(false) };
        Table::<RememberedApp>::new().put_if(&row, Some(&held)).await
    }

    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn roots_of(&self, accounts: Vec<String>) -> Result<Vec<Entry>> {
        if host::user().is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        let answer = host::query(query_text(&accounts)?).await?;
        read_answer(&accounts, &answer)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [Remembered, RememberedApp],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&KeyRoots, &m.method, &m.body).await
    },
}
