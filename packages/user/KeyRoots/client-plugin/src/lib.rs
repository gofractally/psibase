//! The key roots directory's client plugin: `key-roots`'s
//! `/client/client-plugin.wasm`.
//!
//! One method, for any app's plugin: what the directory says of some
//! account names. It asks its own service (the query is answered to any
//! signed-in account), keeps nothing and asks nobody anything. What an
//! app makes of an entry (the peer's key in the app, a note sealed to it)
//! is pure code in the interface crate; the private half is the host's
//! (`host::app_decap`, `host::app_sign`: the vault does it).

pub use key_roots_client_api as api;

use api::{state, ApiHandler, Entry};
use psibase_client_plugin::{host, kind, Error, Result};

struct KeyRoots;

/// The query for these names. A name is checked to be one before it is
/// written into the text.
pub fn query_text(accounts: &[String]) -> Result<String> {
    if accounts.len() > api::MAX_ACCOUNTS {
        return Err(Error::new(format!(
            "at most {} accounts",
            api::MAX_ACCOUNTS
        )));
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
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

/// The entries of an answer, which must be about exactly `accounts`, in
/// order. An answer that is anything else is an error: nothing is guessed.
pub fn read_answer(accounts: &[String], answer: &str) -> Result<Vec<Entry>> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") {
            Error::of(kind::NOT_SIGNED_IN, text)
        } else {
            bad(text)
        });
    }
    let rows = value["data"]["rootsOf"]
        .as_array()
        .ok_or_else(|| bad("rootsOf is not a list"))?;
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
                let number = |name: &str| {
                    roots[name]
                        .as_u64()
                        .ok_or_else(|| bad("a number is missing"))
                };
                let root = |name: &str| {
                    roots[name]
                        .as_str()
                        .and_then(unhex)
                        .filter(|bytes| bytes.len() == api::keys::XPUB_LEN)
                        .ok_or_else(|| bad("a root is not 65 bytes"))
                };
                Entry {
                    account: asked.clone(),
                    state: state::ROOTS,
                    version: u32::try_from(number("version")?)
                        .map_err(|_| bad("a version is not one"))?,
                    suite: u8::try_from(number("suite")?).map_err(|_| bad("a suite is not one"))?,
                    enc_root: root("encRoot")?,
                    sig_root: root("sigRoot")?,
                }
            }
            (Some("no-roots"), true) => Entry {
                account: asked.clone(),
                state: state::NO_ROOTS,
                ..Entry::default()
            },
            (Some("no-account"), true) => Entry {
                account: asked.clone(),
                state: state::NO_ACCOUNT,
                ..Entry::default()
            },
            _ => return Err(bad("a state that is not one")),
        };
        entries.push(entry);
    }
    Ok(entries)
}

impl ApiHandler for KeyRoots {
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
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&KeyRoots, &m.method, &m.body).await
    },
}
