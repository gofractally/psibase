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

use api::{key_state, state, AccountRead, ApiHandler, Entry, KeyOf, Remembered};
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

/// The query for an account's published key. The name is checked to be
/// one before it is written into the text.
pub fn account_query(account: &str) -> Result<String> {
    if api::number_of(account).is_none() {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    Ok(format!("query {{ account(account: \"{account}\") {{ account state suite firstContact }} }}"))
}

/// What an answer to [`account_query`] says, which must be about
/// `account`. Anything else is an error: nothing is guessed.
pub fn read_account(account: &str, answer: &str, block: u32) -> Result<AccountRead> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value.get("errors").and_then(|errors| errors.as_array()).filter(|errors| !errors.is_empty()) {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") { Error::of(kind::NOT_SIGNED_IN, text) } else { bad(text) });
    }
    let row = &value["data"]["account"];
    if row["account"].as_str() != Some(account) {
        return Err(bad("not the account that was asked about"));
    }
    let first = row["firstContact"].as_str().ok_or_else(|| bad("a key is missing"))?;
    match (row["state"].as_str(), first.is_empty()) {
        (Some("first-contact"), false) => Ok(AccountRead {
            state: key_state::KEY,
            suite: row["suite"].as_u64().and_then(|suite| u8::try_from(suite).ok()).ok_or_else(|| bad("a suite is not one"))?,
            first_contact: unhex(first).filter(|bytes| bytes.len() == api::keys::XPUB_LEN).ok_or_else(|| bad("a key is not 65 bytes"))?,
            block,
        }),
        (Some("no-keys"), true) => Ok(AccountRead { state: key_state::NO_KEYS, block, ..AccountRead::default() }),
        (Some("no-account"), true) => Ok(AccountRead { state: key_state::NO_ACCOUNT, block, ..AccountRead::default() }),
        _ => Err(bad("a state that is not one")),
    }
}

/// The directory's word on `account` now, with the block it was read at.
async fn account_now(account: &str) -> Result<AccountRead> {
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let read = host::read(account_query(account)?).await?;
    let text = String::from_utf8(read.body).map_err(|_| Error::new("the service's answer is not text"))?;
    read_account(account, &text, read.block.map_or(0, |stamp| stamp.number))
}

/// The question a person is asked about a changed key. THE FIRST CHOICE
/// IS THE ONE THAT CHANGES NOTHING: a client that answers for an absent
/// person answers the first.
pub fn changed_question(account: &str, was: &[u8], now: &[u8]) -> host::Question {
    host::Question {
        title: format!("{account}'s key has changed"),
        text: format!(
            "{account}'s key has changed since you last wrote to them. This happens when they start again with another passkey; it also happens when someone else controls their account.\n\nBefore: {}\nNow:    {}",
            api::fingerprint(was),
            api::fingerprint(now)
        ),
        choices: vec!["Do not use the new key".into(), "Use the new key".into()],
    }
}

impl ApiHandler for KeyRoots {
    async fn key_of(&self, account: String, app: String) -> Result<KeyOf> {
        if api::number_of(&app).is_none() {
            return Err(Error::new(format!("{app:?} is not an app's name")));
        }
        let read = account_now(&account).await?;
        let table = Table::<Remembered>::new();
        let held = table.get(&account).await?;
        let (answer, remember) = api::decide(&account, &app, &read, held.as_ref()).map_err(|why| Error::new(format!("{account}'s published key: {why}")))?;
        if let Some(row) = remember {
            // (Only where nothing was remembered: another task that remembered one meanwhile is not written over.)
            if !table.put_if(&row, None).await? {
                let held = table.get(&account).await?;
                return api::decide(&account, &app, &read, held.as_ref()).map(|(answer, _)| answer).map_err(|why| Error::new(format!("{account}'s published key: {why}")));
            }
        }
        Ok(answer)
    }

    async fn review_key(&self, account: String) -> Result<bool> {
        let read = account_now(&account).await?;
        let table = Table::<Remembered>::new();
        let Some(held) = table.get(&account).await? else { return Ok(false) };
        if read.state != key_state::KEY || held.first_contact == read.first_contact {
            return Ok(false);
        }
        let Some(row) = api::adopted(&account, &read) else { return Err(Error::new(format!("{account}'s published key cannot be read"))) };
        if host::ask(changed_question(&account, &held.first_contact, &read.first_contact)).await? != 1 {
            return Ok(false);
        }
        // (Over the very row the person was shown the fingerprint of, or not at all.)
        table.put_if(&row, Some(&held)).await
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
    tables: [Remembered],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&KeyRoots, &m.method, &m.body).await
    },
}
