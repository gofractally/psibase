//! The Hosts registry's client plugin: `hosts`'s
//! `/client/client-plugin.wasm`.
//!
//! It asks its own service through the person's own node, keeps nothing
//! and asks nobody anything. The query text and the reading of an answer
//! are here and nowhere else: an answer that is not what was asked for is
//! an error, never a guess.

pub use hosts_client_api as api;

use api::{ApiHandler, DepositsHandler, Host, OwnHandler};
use psibase_client_plugin::{envelope, host, kind, method, Error, MethodNumber, Result};
use serde_json::Value;

struct Hosts;

/// The number of the account `text` says: a name, or the text of an
/// account's number (`#` and 13 characters), either with `+N`. None: text
/// that is no account's, and nothing.
///
/// AN ACCOUNT IS A NUMBER, AND IS COMPARED AS ONE. The registry writes an
/// account as the text of its number, which for an account whose name
/// does not fit the number (a hashed account) is `#…` and never the name:
/// two texts of one account. So an account's text from the registry is
/// never compared with the text a caller named it by, and never held to
/// the rule for a NAME (`psibase_client_plugin::names`,
/// gofractally/psibase#2718).
pub fn account_number(text: &str) -> Option<u64> {
    Some(psibase_names::account_number_from_str(text)).filter(|number| *number != 0)
}

/// Whether `text` says an account ([`account_number`]): what goes into a
/// query's text, and what a list of the registry holds. (The names coder
/// reads nothing with a quote, a space or a capital as an account.)
pub fn is_account(text: &str) -> bool {
    account_number(text).is_some()
}

/// A domain as the registry keeps one: lower case, labels of letters,
/// digits and `-`, at least two, no port, no dot at the end.
pub fn is_domain(name: &str) -> bool {
    name.len() <= 253
        && name.split('.').count() >= 2
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

const HOST_FIELDS: &str = "account name pitch props about services countries domains hostKey storagePrice netPrice cpuPrice creditLimit since rating { reviews tenths bars } primary listed producer";

pub fn host_query(account: &str) -> Result<String> {
    if !is_account(account) {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    Ok(format!(
        "query {{ host(account: \"{account}\") {{ {HOST_FIELDS} }} }}"
    ))
}

pub fn claimants_query(domain: &str) -> Result<String> {
    if !is_domain(domain) {
        return Err(Error::new(format!(
            "{domain:?} is not a domain a host can register"
        )));
    }
    Ok(format!("query {{ claimants(domain: \"{domain}\") }}"))
}

fn bad(what: &str) -> Error {
    Error::new(format!("the Hosts registry's answer: {what}"))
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

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

fn text(row: &Value, name: &str) -> Result<String> {
    row[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| bad(&format!("{name} is missing")))
}

fn texts(row: &Value, name: &str) -> Result<Vec<String>> {
    row[name]
        .as_array()
        .ok_or_else(|| bad(&format!("{name} is not a list")))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| bad(&format!("{name} is not a list of words")))
        })
        .collect()
}

fn number(row: &Value, name: &str) -> Result<u64> {
    // (A 64-bit number comes as its digits where pssz is written out as JSON: both are read.)
    row[name]
        .as_u64()
        .or_else(|| row[name].as_str().and_then(|digits| digits.parse().ok()))
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

/// The host of an answer to [`host_query`] for `account`. None: it is not
/// a registered host. Whether the row is the one asked about is said by
/// the two accounts' NUMBERS ([`account_number`]); the host is answered
/// under the text it was asked for by.
pub fn read_host(account: &str, answer: &str) -> Result<Option<Host>> {
    let data = data(answer)?;
    let row = &data["host"];
    if row.is_null() {
        return Ok(None);
    }
    let of = row["account"].as_str().and_then(account_number);
    if of.is_none() || of != account_number(account) {
        return Err(bad("not the account that was asked about"));
    }
    let key = unhex(&text(row, "hostKey")?)
        .filter(|key| key.is_empty() || key.len() == 33)
        .ok_or_else(|| bad("a key that is not 33 bytes"))?;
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
        bars: rating["bars"]
            .as_array()
            .ok_or_else(|| bad("bars is not a list"))?
            .iter()
            .map(|v| {
                v.as_u64()
                    .map(|n| n as u32)
                    .ok_or_else(|| bad("bars is not a list of numbers"))
            })
            .collect::<Result<_>>()?,
        primary: number(row, "primary")? as u32,
        listed: number(row, "listed")? as u32,
        producer: row["producer"]
            .as_bool()
            .ok_or_else(|| bad("producer is missing"))?,
    }))
}

/// The accounts of an answer's list `field`, each as the registry wrote
/// it (the text of its number: `#…` for an account whose name does not
/// fit it); anything in it that is no account's text is an error.
pub fn read_accounts(field: &str, answer: &str) -> Result<Vec<String>> {
    let data = data(answer)?;
    let names = texts(&data, field)?;
    if names.iter().any(|name| !is_account(name)) {
        return Err(bad("a name that is not an account's"));
    }
    Ok(names)
}

/// The query for the signed-in account's cap for `host`.
pub fn cap_query(account: &str, host: &str) -> Result<String> {
    if !is_account(account) || !is_account(host) {
        return Err(Error::new("not an account name"));
    }
    Ok(format!("query {{ deposit(account: \"{account}\", host: \"{host}\") {{ account host cap capLower capLowerFrom month drawnThisMonth }} }}"))
}

/// The cap of an answer to [`cap_query`] for `account` and `host`.
pub fn read_cap(account: &str, host: &str, answer: &str) -> Result<api::Cap> {
    let data = data(answer)?;
    let row = &data["deposit"];
    if text(row, "account")? != account || text(row, "host")? != host {
        return Err(bad("a cap of another account or host than the one asked"));
    }
    let digits = |name: &str| -> Result<String> {
        let value = text(row, name)?;
        if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad("an amount that is not digits"));
        }
        Ok(value)
    };
    let month = |name: &str| -> Result<u32> {
        u32::try_from(number(row, name)?).map_err(|_| bad("a month that is not one"))
    };
    Ok(api::Cap {
        cap: digits("cap")?,
        lower: digits("capLower")?,
        lower_from: month("capLowerFrom")?,
        month: month("month")?,
        drawn: digits("drawnThisMonth")?,
    })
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

    async fn my_cap(&self, host: String) -> Result<api::Cap> {
        own_page()?;
        let user = signed_in()?;
        let answer = host::query(cap_query(&user, &host)?).await?;
        read_cap(&user, &host, &answer)
    }
}

/// An account's number, as an action takes it.
fn number_of(name: &str) -> Result<u64> {
    account_number(name).ok_or_else(|| Error::new(format!("{name:?} is not an account name")))
}

/// The packed arguments of the service's actions that name one host.
pub fn host_action(host: &str) -> Result<Vec<u8>> {
    Ok(psio::to_pssz(&(number_of(host)?,)))
}

/// The packed arguments of the service's `setCap`.
pub fn cap_action(host: &str, cap: &str) -> Result<Vec<u8>> {
    let cap: u64 = Some(cap)
        .filter(|c| !c.is_empty() && c.len() <= 20 && c.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| Error::new("the cap is digits"))?;
    Ok(psio::to_pssz(&(number_of(host)?, cap)))
}

/// The packed arguments of the service's `claim`.
pub fn claim_action(
    account: &str,
    app: &str,
    period: u32,
    amount: &str,
    statement: &[u8],
) -> Result<Vec<u8>> {
    let amount: u64 = Some(amount)
        .filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|a| a.parse().ok())
        .filter(|a| *a > 0)
        .ok_or_else(|| Error::new("the amount is digits, and more than nothing"))?;
    let statement: [u8; 32] = statement
        .try_into()
        .map_err(|_| Error::new("the statement's digest is 32 bytes"))?;
    if !(1..=12).contains(&(period % 100)) || period < 200_001 {
        return Err(Error::new("the month is year * 100 + month"));
    }
    Ok(psio::to_pssz(&(
        number_of(account)?,
        number_of(app)?,
        period,
        amount,
        statement,
    )))
}

/// THE GATE of what changes anything, and of what is the person's own to
/// see (the cap, and what a host drew): the Hosts app's own page, signed
/// in. No other app's plugin or page: an app the person merely opened is
/// not told their money. NO CALLER PASSES BY ITS NAME, the dock's plugin
/// (`home`) no more than another: who holds an account of a name is the
/// chain's to say, and nothing here asks it.
fn own_page() -> Result<()> {
    if host::origin() != host::service()
        || !envelope::is_view(&host::sender())
        || envelope::app_of(&host::sender()) != host::service()
    {
        return Err(Error::new(
            "own page only: this is done by the Hosts app's own page",
        ));
    }
    signed_in().map(|_| ())
}

/// One action of the service, shown to the person, signed, pushed. The
/// answer is the transaction's id as a page shows it: hex, and nothing
/// where the host states none.
async fn act(method: MethodNumber, data: Vec<u8>) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    let applied = transaction.submit().await?;
    Ok(applied.id.map(psio::to_hex_lower).unwrap_or_default())
}

/// The packed arguments of the service's `setMyHosts`.
pub fn my_hosts_action(hosts: &[String]) -> Result<Vec<u8>> {
    if hosts.len() > api::MAX_MY_HOSTS {
        return Err(Error::new(format!(
            "a list is at most {} hosts",
            api::MAX_MY_HOSTS
        )));
    }
    let numbers = hosts
        .iter()
        .map(|host| number_of(host))
        .collect::<Result<Vec<u64>>>()?;
    if (1..numbers.len()).any(|i| numbers[..i].contains(&numbers[i])) {
        return Err(Error::new("a host is in the list once"));
    }
    Ok(psio::to_pssz(&(numbers,)))
}

/// The packed arguments of the service's `review`.
pub fn review_action(host: &str, stars: u8, text: &str) -> Result<Vec<u8>> {
    if !(1..=5).contains(&stars) {
        return Err(Error::new("1 to 5 stars"));
    }
    Ok(psio::to_pssz(&(number_of(host)?, stars, text.to_string())))
}

impl OwnHandler for Hosts {
    async fn set_my_hosts(&self, hosts: Vec<String>) -> Result<String> {
        own_page()?;
        act(method!("setMyHosts"), my_hosts_action(&hosts)?).await
    }
    async fn post_review(&self, host: String, stars: u8, text: String) -> Result<String> {
        own_page()?;
        act(method!("review"), review_action(&host, stars, &text)?).await
    }
    async fn remove_review(&self, host: String) -> Result<String> {
        own_page()?;
        act(method!("removeReview"), host_action(&host)?).await
    }
}

impl DepositsHandler for Hosts {
    async fn set_cap(&self, host: String, cap: String) -> Result<String> {
        own_page()?;
        act(method!("setCap"), cap_action(&host, &cap)?).await
    }
    async fn give_notice(&self, host: String) -> Result<String> {
        own_page()?;
        act(method!("giveNotice"), host_action(&host)?).await
    }
    async fn cancel_notice(&self, host: String) -> Result<String> {
        own_page()?;
        act(method!("cancelNotice"), host_action(&host)?).await
    }
    async fn take_back(&self, host: String) -> Result<String> {
        own_page()?;
        act(method!("takeBack"), host_action(&host)?).await
    }
    async fn set_notice(&self, seconds: u32) -> Result<String> {
        own_page()?;
        if seconds > 90 * 86_400 {
            return Err(Error::new("a notice is at most ninety days"));
        }
        act(method!("setNotice"), psio::to_pssz(&(seconds,))).await
    }
    async fn claim(
        &self,
        account: String,
        app: String,
        period: u32,
        amount: String,
        statement: Vec<u8>,
    ) -> Result<String> {
        own_page()?;
        act(
            method!("claim"),
            claim_action(&account, &app, period, &amount, &statement)?,
        )
        .await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::deposits::Tag, api::own::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        match api::api_dispatch(&Hosts, &m.method, &m.body).await {
            Err(error) if error.is_unknown_method() => match api::deposits_dispatch(&Hosts, &m.method, &m.body).await {
                Err(error) if error.is_unknown_method() => api::own_dispatch(&Hosts, &m.method, &m.body).await,
                other => other,
            },
            other => other,
        }
    },
}
