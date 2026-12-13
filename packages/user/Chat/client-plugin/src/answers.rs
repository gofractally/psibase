//! The one module of query text and answer parsing: what is asked of
//! Chat's query service (`r-chat`), and what its answers are. Nothing else
//! in the plugin, and nothing in a view, knows what an answer looks like.
//! It needs no host, so the chain tests compile it too
//! (`service/src/tests.rs`) and ask the real service these texts.
//!
//! The text is GraphQL; the service takes compiled queries (pql) only, and
//! the plugin's HOST compiles the text and writes the pssz answer as the
//! JSON of a GraphQL response. No compiler is linked here.

use psibase_client_plugin::{Error, Result};
use serde_json::Value;

/// The most accounts one `keysOf` names (the service's bound).
pub const MAX_KEYS: usize = 32;
/// The mails of one page of the inbox (the service's most).
pub const INBOX_PAGE: u32 = 50;

/// A row of the key directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyRow {
    pub account: String,
    pub version: u32,
    pub enc_key: Vec<u8>,
    pub sign_key: Vec<u8>,
}

/// What the service says of an account name: whether the network has
/// such an account, and its chat keys if it has set any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub account: String,
    pub exists: bool,
    pub keys: Option<KeyRow>,
}

/// A mail of the user's inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailRow {
    pub id: u64,
    pub from: String,
    pub sent: u32,
    pub expires: u32,
    pub size: u32,
    pub body: Vec<u8>,
}

/// One page of the inbox. `more`: there is another, after `end`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InboxPage {
    pub mails: Vec<MailRow>,
    pub more: bool,
    pub end: Option<String>,
}

/// A string as GraphQL text takes it.
pub fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

/// The key rows of up to [`MAX_KEYS`] accounts, in the order asked.
pub fn keys_of(accounts: &[String]) -> String {
    let names: Vec<String> = accounts.iter().map(|account| quoted(account)).collect();
    format!(
        "query {{ keysOf(accounts: [{}]) {{ account version encKey signKey }} }}",
        names.join(", ")
    )
}

/// Whether up to [`MAX_KEYS`] names are accounts, and their key rows, in the order asked.
pub fn accounts_of(accounts: &[String]) -> String {
    let names: Vec<String> = accounts.iter().map(|account| quoted(account)).collect();
    format!("query {{ accountsOf(accounts: [{}]) {{ account exists keys {{ account version encKey signKey }} }} }}", names.join(", "))
}

/// One page of `user`'s inbox, oldest first. `bodies`: with each mail's
/// body (without: only what is there).
pub fn inbox(user: &str, after: Option<&str>, bodies: bool) -> String {
    let after = after
        .map(|cursor| format!(", after: {}", quoted(cursor)))
        .unwrap_or_default();
    let body = if bodies { " body" } else { "" };
    format!(
        "query {{ inbox(user: {}, first: {INBOX_PAGE}{after}) {{ edges {{ node {{ id from sent expires size{body} }} }} pageInfo {{ hasNextPage endCursor }} }} }}",
        quoted(user)
    )
}

/// One mail of `user`'s inbox, by its id.
pub fn mail(user: &str, id: u64) -> String {
    format!(
        "query {{ mail(user: {}, id: {id}) {{ id from sent expires size body }} }}",
        quoted(user)
    )
}

/// What a subscription asks: nothing that is kept.
pub const PULSE: &str = "query { headBlock }";

// ---------------------------------------------------------------- answers

/// The data of a GraphQL answer; a refusal is the failure, in the
/// service's words.
pub fn data(answer: &[u8]) -> Result<Value> {
    let mut answer: Value = serde_json::from_slice(answer)
        .map_err(|e| Error::new(format!("the chat service's answer: {e}")))?;
    if let Some(error) = answer
        .get("errors")
        .and_then(Value::as_array)
        .and_then(|errors| errors.first())
    {
        return Err(Error::new(
            error
                .get("message")
                .and_then(Value::as_str)
                .map_or_else(|| error.to_string(), str::to_string),
        ));
    }
    match answer.get_mut("data").map(Value::take) {
        Some(data) if !data.is_null() => Ok(data),
        _ => Err(Error::new("the chat service gave no answer")),
    }
}

/// A number of an answer: a number, or text where JSON's number would not hold it.
fn number(value: &Value, name: &str) -> Result<u64> {
    let field = &value[name];
    field
        .as_u64()
        .or_else(|| field.as_str().and_then(|text| text.parse().ok()))
        .ok_or_else(|| Error::new(format!("the chat service's answer: {name} is not a number")))
}

fn text(value: &Value, name: &str) -> Result<String> {
    value[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| Error::new(format!("the chat service's answer: {name} is not text")))
}

fn bytes(value: &Value, name: &str) -> Result<Vec<u8>> {
    psio::hex::from_hex(&text(value, name)?)
        .map_err(|_| Error::new(format!("the chat service's answer: {name} is not hex")))
}

fn key_row(value: &Value) -> Result<KeyRow> {
    Ok(KeyRow {
        account: text(value, "account")?,
        version: number(value, "version")? as u32,
        enc_key: bytes(value, "encKey")?,
        sign_key: bytes(value, "signKey")?,
    })
}

fn mail_row(value: &Value) -> Result<MailRow> {
    Ok(MailRow {
        id: number(value, "id")?,
        from: text(value, "from")?,
        sent: number(value, "sent")? as u32,
        expires: number(value, "expires")? as u32,
        size: number(value, "size")? as u32,
        // (Not asked for where only the ids are wanted.)
        body: if value["body"].is_null() {
            Vec::new()
        } else {
            bytes(value, "body")?
        },
    })
}

/// The answer to [`keys_of`]: none for an account that has set no keys.
pub fn read_keys(answer: &[u8]) -> Result<Vec<Option<KeyRow>>> {
    let data = data(answer)?;
    let rows = data["keysOf"]
        .as_array()
        .ok_or_else(|| Error::new("the chat service's answer: keysOf is not a list"))?;
    rows.iter()
        .map(|row| {
            if row.is_null() {
                Ok(None)
            } else {
                key_row(row).map(Some)
            }
        })
        .collect()
}

/// The answer to [`accounts_of`].
pub fn read_accounts(answer: &[u8]) -> Result<Vec<Known>> {
    let data = data(answer)?;
    let rows = data["accountsOf"]
        .as_array()
        .ok_or_else(|| Error::new("the chat service's answer: accountsOf is not a list"))?;
    rows.iter()
        .map(|row| {
            Ok(Known {
                account: text(row, "account")?,
                exists: row["exists"].as_bool().ok_or_else(|| {
                    Error::new("the chat service's answer: exists is not yes or no")
                })?,
                keys: if row["keys"].is_null() {
                    None
                } else {
                    Some(key_row(&row["keys"])?)
                },
            })
        })
        .collect()
}

/// The answer to [`inbox`].
pub fn read_inbox(answer: &[u8]) -> Result<InboxPage> {
    let data = data(answer)?;
    let page = &data["inbox"];
    let edges = page["edges"]
        .as_array()
        .ok_or_else(|| Error::new("the chat service's answer: inbox has no edges"))?;
    Ok(InboxPage {
        mails: edges
            .iter()
            .map(|edge| mail_row(&edge["node"]))
            .collect::<Result<_>>()?,
        more: page["pageInfo"]["hasNextPage"].as_bool().unwrap_or(false),
        end: page["pageInfo"]["endCursor"].as_str().map(str::to_string),
    })
}

/// The answer to [`mail`]: none if it is not there (any more).
pub fn read_mail(answer: &[u8]) -> Result<Option<MailRow>> {
    let data = data(answer)?;
    if data["mail"].is_null() {
        return Ok(None);
    }
    mail_row(&data["mail"]).map(Some)
}
