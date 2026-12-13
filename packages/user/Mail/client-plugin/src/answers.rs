//! The one module of query text and answer parsing: what is asked of
//! ChainMail's query service (`r-mail`) and what its answers are. It needs
//! no host, so the chain tests can ask the real service these texts.
//!
//! The text is GraphQL; the plugin's host compiles it and writes the answer
//! as the JSON of a GraphQL response.

use psibase_client_plugin::{Error, Result};
use serde_json::Value;

/// The most accounts one `accountsOf` names.
pub const MAX_ACCOUNTS: usize = 32;
pub const INBOX_PAGE: u32 = 50;

/// A pointer of the mailbox: where a sealed message is and until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    pub id: u64,
    pub from: String,
    pub provider: String,
    pub cid: Vec<u8>,
    pub size: u32,
    pub sent: u32,
    pub expires: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InboxPage {
    pub pointers: Vec<Pointer>,
    pub more: bool,
    pub end: Option<String>,
}

pub fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// Whether up to [`MAX_ACCOUNTS`] names are accounts, in the order asked.
pub fn accounts_of(accounts: &[String]) -> String {
    let names: Vec<String> = accounts.iter().map(|account| quoted(account)).collect();
    format!("query {{ accountsOf(accounts: [{}]) {{ account exists }} }}", names.join(", "))
}

/// One page of `user`'s mailbox, oldest first.
pub fn inbox(user: &str, after: Option<&str>) -> String {
    let after = after.map(|cursor| format!(", after: {}", quoted(cursor))).unwrap_or_default();
    format!("query {{ inbox(user: {}, first: {INBOX_PAGE}{after}) {{ edges {{ node {{ id from provider cid size sent expires }} }} pageInfo {{ hasNextPage endCursor }} }} }}", quoted(user))
}

/// The sealed bytes a pointer of `user`'s names.
pub fn body(user: &str, id: u64) -> String {
    format!("query {{ body(user: {}, id: {id}) }}", quoted(user))
}

/// Who knocked at `user`'s door.
pub fn knocks(user: &str) -> String {
    format!("query {{ knocks(user: {}) {{ from to at }} }}", quoted(user))
}

fn wrong(what: &str) -> Error {
    Error::new(format!("the mail service's answer: {what}"))
}

/// The data of a GraphQL answer; a refusal is the failure, in the service's words.
pub fn data(answer: &[u8]) -> Result<Value> {
    let mut answer: Value = serde_json::from_slice(answer).map_err(|e| wrong(&e.to_string()))?;
    if let Some(error) = answer.get("errors").and_then(Value::as_array).and_then(|errors| errors.first()) {
        return Err(Error::new(error.get("message").and_then(Value::as_str).map_or_else(|| error.to_string(), str::to_string)));
    }
    match answer.get_mut("data").map(Value::take) {
        Some(data) if !data.is_null() => Ok(data),
        _ => Err(wrong("there is none")),
    }
}

fn number(value: &Value, name: &str) -> Result<u64> {
    let field = &value[name];
    field.as_u64().or_else(|| field.as_str().and_then(|text| text.parse().ok())).ok_or_else(|| wrong(&format!("{name} is not a number")))
}

fn text(value: &Value, name: &str) -> Result<String> {
    value[name].as_str().map(str::to_string).ok_or_else(|| wrong(&format!("{name} is not text")))
}

/// The answer to [`accounts_of`]: whether each is an account, in the order asked.
pub fn read_accounts(answer: &[u8]) -> Result<Vec<bool>> {
    let data = data(answer)?;
    let rows = data["accountsOf"].as_array().ok_or_else(|| wrong("accountsOf is not a list"))?;
    rows.iter().map(|row| row["exists"].as_bool().ok_or_else(|| wrong("exists is not yes or no"))).collect()
}

pub fn read_inbox(answer: &[u8]) -> Result<InboxPage> {
    let data = data(answer)?;
    let page = &data["inbox"];
    let edges = page["edges"].as_array().ok_or_else(|| wrong("inbox has no edges"))?;
    let pointers = edges
        .iter()
        .map(|edge| {
            let node = &edge["node"];
            Ok(Pointer {
                id: number(node, "id")?,
                from: text(node, "from")?,
                provider: text(node, "provider")?,
                cid: psio::hex::from_hex(&text(node, "cid")?).map_err(|_| wrong("cid is not hex"))?,
                size: number(node, "size")? as u32,
                sent: number(node, "sent")? as u32,
                expires: number(node, "expires")? as u32,
            })
        })
        .collect::<Result<_>>()?;
    Ok(InboxPage { pointers, more: page["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false), end: page["pageInfo"]["endCursor"].as_str().map(str::to_string) })
}

/// The answer to [`body`]: none if it is not there (any more).
pub fn read_body(answer: &[u8]) -> Result<Option<Vec<u8>>> {
    let data = data(answer)?;
    match data["body"].as_str() {
        None => Ok(None),
        Some(hex) => psio::hex::from_hex(hex).map(Some).map_err(|_| wrong("body is not hex")),
    }
}

/// The answer to [`knocks`]: who knocked.
pub fn read_knocks(answer: &[u8]) -> Result<Vec<String>> {
    let data = data(answer)?;
    let rows = data["knocks"].as_array().ok_or_else(|| wrong("knocks is not a list"))?;
    rows.iter().map(|row| text(row, "from")).collect()
}
