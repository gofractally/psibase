//! auth-sig's client plugin: the reads of the account page, for a terminal
//! and (next) for the web page. See the interface crate for what it is.
//!
//! THE ONE PLACE OF QUERY TEXT AND ANSWER PARSING of this plugin is the
//! block below (`*_query`, `read_*`): when auth-sig answers pql, that
//! block is what changes.

pub use auth_sig_client_api as api;

use api::{ApiHandler, KeyInfo, Pending, Status};
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

struct AuthSig;

/// What an account name may be: checked before it is put into a query.
pub fn is_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 24
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// ------------------------------------------------- query text and parsing

const STATUS_FIELDS: &str = "account state stateUntil partner pauseSeconds freezeSeconds owner { key verifier seq } active { key verifier seq } pending { kind partner pauseSeconds freezeSeconds requested } recoveryRequests { id }";

pub fn status_query(account: &str) -> Result<String> {
    if !is_account(account) {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    Ok(format!(
        "query {{ account(name: \"{account}\") {{ {STATUS_FIELDS} }} }}"
    ))
}

/// One page of `accountsByPartner` or `requestsForPartner`.
pub fn partner_query(list: &str, partner: &str, after: Option<&str>) -> Result<String> {
    if !is_account(partner) {
        return Err(Error::new(format!("{partner:?} is not an account name")));
    }
    let after = match after {
        Some(cursor) => {
            serde_json::to_string(cursor).map_err(|_| bad("a cursor that is not text"))?
        }
        None => "null".to_string(),
    };
    Ok(format!(
        "query {{ {list}(partner: \"{partner}\", first: 100, after: {after}) {{ pageInfo {{ hasNextPage endCursor }} edges {{ node {{ {STATUS_FIELDS} }} }} }} }}"
    ))
}

fn bad(what: &str) -> Error {
    Error::new(format!("the account service's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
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
    Ok(value["data"].take())
}

fn text(row: &Value, name: &str) -> Result<String> {
    row[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| bad(&format!("{name} is missing")))
}

/// Text, or empty where the chain has nothing.
fn text_or_none(row: &Value, name: &str) -> Result<String> {
    match &row[name] {
        Value::Null => Ok(String::new()),
        Value::String(text) => Ok(text.clone()),
        _ => Err(bad(&format!("{name} is not text"))),
    }
}

fn number(row: &Value, name: &str) -> Result<u64> {
    row[name]
        .as_u64()
        .or_else(|| row[name].as_str().and_then(|digits| digits.parse().ok()))
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

fn seconds(row: &Value, name: &str) -> Result<u32> {
    u32::try_from(number(row, name)?).map_err(|_| bad(&format!("{name} is too long a time")))
}

/// The last characters of a key's text, without its frame and padding.
pub fn ending(pem: &str) -> String {
    let body: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .flat_map(|line| line.chars())
        .filter(|c| !c.is_whitespace() && *c != '=')
        .collect();
    let from = body.len().saturating_sub(8);
    body.get(from..).unwrap_or("").to_string()
}

fn key(row: &Value, name: &str) -> Result<KeyInfo> {
    let key = &row[name];
    if !key.is_object() {
        return Err(bad(&format!("{name} is missing")));
    }
    Ok(KeyInfo {
        verifier: text(key, "verifier")?,
        sequence: number(key, "seq")?,
        ending: ending(&text(key, "key")?),
    })
}

fn status_of(row: &Value) -> Result<Status> {
    let state = text(row, "state")?.to_lowercase();
    if !matches!(state.as_str(), "normal" | "paused" | "frozen") {
        return Err(bad("a state that is none of normal, paused, frozen"));
    }
    let pending = match &row["pending"] {
        Value::Null => None,
        p => Some(Pending {
            kind: text(p, "kind")?,
            partner: text_or_none(p, "partner")?,
            pause_seconds: if p["pauseSeconds"].is_null() {
                0
            } else {
                seconds(p, "pauseSeconds")?
            },
            freeze_seconds: if p["freezeSeconds"].is_null() {
                0
            } else {
                seconds(p, "freezeSeconds")?
            },
            requested: text(p, "requested")?,
        }),
    };
    Ok(Status {
        account: text(row, "account")?,
        found: true,
        state,
        until: text_or_none(row, "stateUntil")?,
        sign_in: key(row, "active")?,
        owner: key(row, "owner")?,
        partner: text_or_none(row, "partner")?,
        pause_seconds: seconds(row, "pauseSeconds")?,
        freeze_seconds: seconds(row, "freezeSeconds")?,
        pending,
        recovery_requests: row["recoveryRequests"]
            .as_array()
            .ok_or_else(|| bad("recoveryRequests is not a list"))?
            .len() as u32,
    })
}

/// The answer to `status_query(account)`.
pub fn read_status(account: &str, answer: &str) -> Result<Status> {
    let data = data(answer)?;
    let row = &data["account"];
    if row.is_null() {
        return Ok(Status {
            account: account.to_string(),
            ..Status::default()
        });
    }
    let mut status = status_of(row)?;
    // WHOSE THE ANSWER IS, IS SAID BY NUMBER. `account` is the NAME that
    // was asked (who is signed in, or what a person typed); the answer's
    // account is the text of the record's NUMBER, which for an account
    // whose name does not fit the number (a hashed one) is `#...` and
    // never that name: the two texts are not compared
    // (`psibase_client_plugin::names`, gofractally/psibase#2718).
    let number = psibase_client_plugin::AccountNumber::of_account;
    if number(account).is_none() || number(&status.account) != number(account) {
        return Err(bad("not the account that was asked about"));
    }
    // Said under the name it was asked by, as "no record" is above.
    status.account = account.to_string();
    Ok(status)
}

/// One page of a partner's list: its accounts, and the cursor of the next page if there is one.
pub fn read_partner_page(list: &str, answer: &str) -> Result<(Vec<Status>, Option<String>)> {
    let data = data(answer)?;
    let connection = &data[list];
    let rows = connection["edges"]
        .as_array()
        .ok_or_else(|| bad("no list"))?
        .iter()
        .map(|edge| status_of(&edge["node"]))
        .collect::<Result<Vec<_>>>()?;
    let next = match connection["pageInfo"]["hasNextPage"].as_bool() {
        Some(true) => Some(text(&connection["pageInfo"], "endCursor")?),
        Some(false) => None,
        None => return Err(bad("no page information")),
    };
    Ok((rows, next))
}

// ----------------------------------------------------------------- the API

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// Every account of one of the partner's two lists (they are short: the accounts one person invited).
async fn partner_list(list: &str) -> Result<Vec<Status>> {
    let user = signed_in()?;
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    // (At most 20 pages: a list that never ends is the service's fault, not a reason to spin.)
    for _ in 0..20 {
        let answer = host::query(partner_query(list, &user, after.as_deref())?).await?;
        let (rows, next) = read_partner_page(list, &answer)?;
        all.extend(rows);
        match next {
            Some(cursor) => after = Some(cursor),
            None => break,
        }
    }
    Ok(all)
}

impl ApiHandler for AuthSig {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn status(&self, account: String) -> Result<Status> {
        let account = if account.is_empty() {
            signed_in()?
        } else {
            account
        };
        let answer = host::query(status_query(&account)?).await?;
        read_status(&account, &answer)
    }

    async fn partner_of(&self) -> Result<Vec<String>> {
        Ok(partner_list("accountsByPartner")
            .await?
            .into_iter()
            .map(|status| status.account)
            .collect())
    }

    async fn waiting(&self) -> Result<Vec<Status>> {
        partner_list("requestsForPartner").await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&AuthSig, &m.method, &m.body).await
    },
}
