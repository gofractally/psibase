//! The Hosts registry's client plugin: `hosts`'s
//! `/client/client-plugin.wasm`.
//!
//! It asks its own service through the person's own node, keeps nothing
//! and asks nobody anything. The query text and the reading of an answer
//! are here and nowhere else: an answer that is not what was asked for is
//! an error, never a guess.

pub use hosts_client_api as api;

use api::{ApiHandler, Host};
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

struct Hosts;

/// Only `a-z`, `0-9`, `-`: what an account's name is made of.
pub fn is_account(name: &str) -> bool {
    !name.is_empty() && name.len() <= 18 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A domain as the registry keeps one: lower case, labels of letters,
/// digits and `-`, at least two, no port, no dot at the end.
pub fn is_domain(name: &str) -> bool {
    name.len() <= 253
        && name.split('.').count() >= 2
        && name.split('.').all(|label| !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-') && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

const HOST_FIELDS: &str = "account name pitch props about services countries domains hostKey storagePrice netPrice cpuPrice creditLimit since rating { reviews tenths bars } primary listed producer";

pub fn host_query(account: &str) -> Result<String> {
    if !is_account(account) {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    Ok(format!("query {{ host(account: \"{account}\") {{ {HOST_FIELDS} }} }}"))
}

pub fn claimants_query(domain: &str) -> Result<String> {
    if !is_domain(domain) {
        return Err(Error::new(format!("{domain:?} is not a domain a host can register")));
    }
    Ok(format!("query {{ claimants(domain: \"{domain}\") }}"))
}

fn bad(what: &str) -> Error {
    Error::new(format!("the Hosts registry's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value.get("errors").and_then(|errors| errors.as_array()).filter(|errors| !errors.is_empty()) {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") { Error::of(kind::NOT_SIGNED_IN, text) } else { bad(text) });
    }
    Ok(value["data"].take())
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok()).collect()
}

fn text(row: &Value, name: &str) -> Result<String> {
    row[name].as_str().map(str::to_string).ok_or_else(|| bad(&format!("{name} is missing")))
}

fn texts(row: &Value, name: &str) -> Result<Vec<String>> {
    row[name].as_array().ok_or_else(|| bad(&format!("{name} is not a list")))?.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(&format!("{name} is not a list of words")))).collect()
}

fn number(row: &Value, name: &str) -> Result<u64> {
    // (A 64-bit number comes as its digits where pssz is written out as JSON: both are read.)
    row[name].as_u64().or_else(|| row[name].as_str().and_then(|digits| digits.parse().ok())).ok_or_else(|| bad(&format!("{name} is not a number")))
}

/// The host of an answer to [`host_query`] for `account`. None: it is not
/// a registered host.
pub fn read_host(account: &str, answer: &str) -> Result<Option<Host>> {
    let data = data(answer)?;
    let row = &data["host"];
    if row.is_null() {
        return Ok(None);
    }
    if row["account"].as_str() != Some(account) {
        return Err(bad("not the account that was asked about"));
    }
    let key = unhex(&text(row, "hostKey")?).filter(|key| key.is_empty() || key.len() == 33).ok_or_else(|| bad("a key that is not 33 bytes"))?;
    let rating = &row["rating"];
    Ok(Some(Host {
        account: account.to_string(),
        name: text(row, "name")?,
        pitch: text(row, "pitch")?,
        props: texts(row, "props")?,
        about: text(row, "about")?,
        services: texts(row, "services")?,
        countries: texts(row, "countries")?,
        domains: texts(row, "domains")?,
        key,
        storage_price: text(row, "storagePrice")?,
        net_price: text(row, "netPrice")?,
        cpu_price: text(row, "cpuPrice")?,
        credit_limit: text(row, "creditLimit")?,
        since: number(row, "since")? as u32,
        reviews: number(rating, "reviews")?,
        tenths: number(rating, "tenths")? as u32,
        bars: rating["bars"].as_array().ok_or_else(|| bad("bars is not a list"))?.iter().map(|v| v.as_u64().map(|n| n as u32).ok_or_else(|| bad("bars is not a list of numbers"))).collect::<Result<_>>()?,
        primary: number(row, "primary")? as u32,
        listed: number(row, "listed")? as u32,
        producer: row["producer"].as_bool().ok_or_else(|| bad("producer is missing"))?,
    }))
}

/// The account names of an answer's list `field`; anything in it that is
/// not an account's name is an error.
pub fn read_accounts(field: &str, answer: &str) -> Result<Vec<String>> {
    let data = data(answer)?;
    let names = texts(&data, field)?;
    if names.iter().any(|name| !is_account(name)) {
        return Err(bad("a name that is not an account's"));
    }
    Ok(names)
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

impl ApiHandler for Hosts {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn host(&self, account: String) -> Result<Option<Host>> {
        signed_in()?;
        let answer = host::query(host_query(&account)?).await?;
        read_host(&account, &answer)
    }

    async fn claimants(&self, domain: String) -> Result<Vec<String>> {
        signed_in()?;
        let answer = host::query(claimants_query(&domain)?).await?;
        read_accounts("claimants", &answer)
    }

    async fn hosts_of(&self, account: String) -> Result<Vec<String>> {
        let user = signed_in()?;
        let account = if account.is_empty() { user } else { account };
        if !is_account(&account) {
            return Err(Error::new(format!("{account:?} is not an account name")));
        }
        let answer = host::query(format!("query {{ hostsOf(account: \"{account}\") }}")).await?;
        read_accounts("hostsOf", &answer)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Hosts, &m.method, &m.body).await
    },
}
