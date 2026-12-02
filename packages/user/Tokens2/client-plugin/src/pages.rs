//! Rows of the user's lists beyond what the plugin keeps.
//!
//! The plugin's tables hold the first page of each list (what its
//! subscription's query answers), kept current by events. Rows after that
//! are read here from the service's same root connections, a page at a
//! time, at a block: they are NOT folded with events. A view that shows
//! such a page reads it again when the wallet takes a movement.
//!
//! The answer is shaped as the snapshot is (one connection and no watched
//! tokens), so that `logic` (the one module that knows the service's
//! JSON) reads it: this module adds only the query's text for one list
//! from a cursor, and the cursors, which are the node's and opaque.

use crate::logic::{self, WalletData};
use psibase_client_plugin::{Error, Result};

const TOKEN_FIELDS: &str = "id precision flags nft issued burned maxIssued iconHash symbol";
const ESCROW_FIELDS: &str = "tokenId trustee beneficiary kind tag amount settings memo data";
const HOLDING_FIELDS: &str = "tokenId own heldForOthers heldForMe state claimable { trustee kind amount settings }";

/// The mark of a cursor that continues at the node, after the plugin's
/// tables: `n:<list>:<the node's cursor>`. (A table's cursor is hex.)
pub const NODE: &str = "n:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Holdings,
    HeldForMe,
    WaitingForMe,
    WaitingFromMe,
}

impl List {
    pub fn name(self) -> &'static str {
        match self {
            List::Holdings => "holdings",
            List::HeldForMe => "heldForMe",
            List::WaitingForMe => "waitingForMe",
            List::WaitingFromMe => "waitingFromMe",
        }
    }
    fn fields(self) -> &'static str {
        match self {
            List::Holdings => HOLDING_FIELDS,
            _ => ESCROW_FIELDS,
        }
    }
}

/// Where a list is continued: in which of `lists` (by index), and after
/// which of the node's cursors (empty: after the node's first page, which
/// is what the tables hold).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    pub list: usize,
    pub cursor: String,
}

impl At {
    pub fn parse(cursor: &str) -> Option<At> {
        let rest = cursor.strip_prefix(NODE)?;
        let (list, cursor) = rest.split_once(':')?;
        Some(At { list: list.parse().ok()?, cursor: cursor.to_string() })
    }
    pub fn text(&self) -> String {
        format!("{NODE}{}:{}", self.list, self.cursor)
    }
}

/// A cursor goes into a query's text as the node gave it; one that could
/// end the string it is put in is not one of the node's.
fn quoted(cursor: &str) -> Result<String> {
    if cursor.len() > 200 || cursor.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return Err(Error::new("not a cursor"));
    }
    Ok(format!("\"{cursor}\""))
}

/// The cursor of the end of a list's first page (what the tables hold).
pub fn first_page_end_query(list: List, user: &str) -> Result<String> {
    let user = logic::account(user)?;
    Ok(format!(
        "query {{ {}(user: \"{user}\", first: {}) {{ pageInfo {{ hasNextPage endCursor }} }} }}",
        list.name(),
        psibase_client_plugin::page::MAX_PAGE
    ))
}

/// `first` rows of a list after the node's cursor `after`.
pub fn page_query(list: List, user: &str, first: usize, after: &str) -> Result<String> {
    let user = logic::account(user)?;
    Ok(format!(
        "query {{ {}(user: \"{user}\", first: {first}, after: {}) {{ edges {{ node {{ {} token {{ {TOKEN_FIELDS} }} }} }} \
         pageInfo {{ hasNextPage endCursor }} }} tokens(ids: []) {{ {TOKEN_FIELDS} }} }}",
        list.name(),
        quoted(after)?,
        list.fields(),
    ))
}

/// How a page ended: whether the list has more, and the cursor after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct End {
    pub more: bool,
    pub cursor: String,
}

pub fn end_from_json(list: List, json: &str) -> Result<End> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| Error::new(format!("the wallet's answer: {e}")))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Error::new(format!("the wallet's service refused the query: {}", error["message"].as_str().unwrap_or("?"))));
    }
    let info = &value["data"][list.name()]["pageInfo"];
    Ok(End {
        more: info["hasNextPage"].as_bool().unwrap_or(false),
        cursor: info["endCursor"].as_str().unwrap_or_default().to_string(),
    })
}

/// A page's rows, as the lines of a wallet that holds nothing else, and
/// how it ended.
pub fn page_from_json(list: List, json: &str, me: u64, block: u32) -> Result<(WalletData, End)> {
    let end = end_from_json(list, json)?;
    let view = logic::view_from_snapshot(json, me, block, &[])?;
    Ok((logic::wallet(&view), end))
}
