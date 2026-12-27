//! The plugin's one module of query text and answer parsing: what it asks
//! of the file store's query service and how the answers read. Nothing
//! else in the plugin depends on what an answer looks like.

use crate::api::{Cost, Entry};
use ipfs_core::{self as core, Cid, Digest};
use psibase_client_plugin::{host, Error, Result};
use serde_json::Value;

/// The most content ids one `have` asks about (the query service's limit).
pub const MAX_HAVE: usize = 1024;
/// The content type of a request for one chunk's bytes.
const CHUNK_REQUEST: &str = "application/x-ipfs-chunk";
/// What the subscription asks: nothing that changes; it is there for the events after it.
pub const HEAD_QUERY: &str = "query { have(handles: []) }";

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// The answer's `data`, and the block it was read at (0: not said).
async fn ask(query: String, at_least: Option<u32>) -> Result<(Value, u32)> {
    let read = match at_least {
        Some(block) => host::read_at(query.clone(), block).await,
        None => host::read(query.clone()).await,
    };
    let (body, block) = match read {
        Ok(read) => (read.body, read.block.map_or(0, |stamp| stamp.number)),
        // A client without that service: the plain query, which says no block.
        Err(error) if error.is_unknown_method() => (host::query(query).await?.into_bytes(), 0),
        Err(error) => return Err(error),
    };
    let mut answer: Value = serde_json::from_slice(&body)
        .map_err(|e| Error::new(format!("the file store's answer: {e}")))?;
    match answer.get_mut("data").map(Value::take) {
        Some(data) if !data.is_null() => Ok((data, block)),
        _ => Err(Error::new(format!(
            "the file store refused the query: {}",
            answer.get("errors").cloned().unwrap_or_default()
        ))),
    }
}

fn text(value: &Value, name: &str) -> String {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn number(value: &Value, name: &str) -> u64 {
    value.get(name).and_then(Value::as_u64).unwrap_or_default()
}

pub struct FolderPage {
    pub id: String,
    pub entries: Vec<Entry>,
    pub more: bool,
    pub end: String,
    pub block: u32,
}

/// One page of a folder, after the name `after`. None: there is no such folder.
pub async fn folder(
    account: &str,
    path: &str,
    after: &str,
    at_least: Option<u32>,
) -> Result<Option<FolderPage>> {
    let query = format!(
        "query {{ folder(account: {}, path: {}, first: 200, after: {}) {{ id hasNextPage endCursor entries {{ name kind size contentType handle encoding }} }} }}",
        quoted(account),
        quoted(path),
        quoted(after)
    );
    let (data, block) = ask(query, at_least).await?;
    let Some(page) = data.get("folder").filter(|page| !page.is_null()) else {
        return Ok(None);
    };
    let entries = page.get("entries").and_then(Value::as_array).map(|rows| {
        rows.iter()
            .map(|row| Entry {
                name: text(row, "name"),
                kind: text(row, "kind"),
                size: number(row, "size"),
                content_type: text(row, "contentType"),
                handle: text(row, "handle"),
                encoding: text(row, "encoding"),
            })
            .collect()
    });
    Ok(Some(FolderPage {
        id: text(page, "id"),
        entries: entries.unwrap_or_default(),
        more: page
            .get("hasNextPage")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        end: text(page, "endCursor"),
        block,
    }))
}

/// For each content id: whether the store has it where `tier` needs it
/// (0: where a transaction can read it; 1: anywhere). At most [`MAX_HAVE`].
pub async fn have(cids: &[Cid], tier: u8) -> Result<Vec<bool>> {
    if cids.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<String> = cids.iter().map(|cid| quoted(&cid.to_string())).collect();
    let (data, _) = ask(
        format!("query {{ tiers(handles: [{}]) }}", list.join(",")),
        None,
    )
    .await?;
    let tiers: Vec<i64> = data
        .get("tiers")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|v| v.as_i64().unwrap_or(-1)).collect())
        .unwrap_or_default();
    if tiers.len() != cids.len() {
        return Err(Error::new(
            "the file store's answer does not match the question",
        ));
    }
    Ok(tiers
        .into_iter()
        .map(|stored| stored == 0 || (stored == 1 && tier == core::REPLICATED))
        .collect())
}

pub struct ChunkPage {
    pub size: u64,
    pub pages: u32,
    pub chunks: Vec<(Digest, u32)>,
}

/// One page of a stored file's chunks. None: the store does not have the file.
pub async fn chunks(cid: &Cid, page: u32) -> Result<Option<ChunkPage>> {
    let (data, _) = ask(
        format!(
            "query {{ chunks(handle: {}, page: {page}) {{ size pages chunks {{ hash size }} }} }}",
            quoted(&cid.to_string())
        ),
        None,
    )
    .await?;
    let Some(found) = data.get("chunks").filter(|found| !found.is_null()) else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for row in found
        .get("chunks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let hash = core::digest_of_hex(&text(row, "hash")).ok_or_else(|| {
            Error::new("the file store's answer names a chunk by something that is not a hash")
        })?;
        out.push((hash, number(row, "size") as u32));
    }
    Ok(Some(ChunkPage {
        size: number(found, "size"),
        pages: number(found, "pages") as u32,
        chunks: out,
    }))
}

/// A chunk's bytes, as the store sends them (not checked here).
pub async fn chunk(cid: &Cid) -> Result<Vec<u8>> {
    host::query_as(CHUNK_REQUEST, cid.to_string().into_bytes()).await
}

pub struct Found {
    pub handle: String,
    pub content_type: String,
    /// Empty, or `br`: the stored bytes are the Brotli stream of the file.
    pub encoding: String,
}

/// What the store has under a content id.
pub struct Stat {
    pub stored: bool,
    /// A folder; else a file.
    pub folder: bool,
    /// What a folder's entry for it says: the bytes of every block of it.
    pub tsize: u64,
}

/// For each content id, what the store has under it. At most [`MAX_HAVE`].
pub async fn stat(cids: &[Cid]) -> Result<Vec<Stat>> {
    if cids.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<String> = cids.iter().map(|cid| quoted(&cid.to_string())).collect();
    let (data, _) = ask(
        format!(
            "query {{ stat(handles: [{}]) {{ stored kind tsize }} }}",
            list.join(",")
        ),
        None,
    )
    .await?;
    let rows: Vec<Stat> = data
        .get("stat")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|row| Stat {
                    stored: row.get("stored").and_then(Value::as_bool).unwrap_or(false),
                    folder: text(row, "kind") == "folder",
                    tsize: number(row, "tsize"),
                })
                .collect()
        })
        .unwrap_or_default();
    if rows.len() != cids.len() {
        return Err(Error::new(
            "the file store's answer does not match the question",
        ));
    }
    Ok(rows)
}

/// The bytes of the stored file a content id names. None: the store has
/// nothing whole under it, or a folder.
pub async fn file_size(cid: &Cid) -> Result<Option<u64>> {
    let (data, _) = ask(
        format!(
            "query {{ stat(handles: [{}]) {{ stored kind size }} }}",
            quoted(&cid.to_string())
        ),
        None,
    )
    .await?;
    let rows = data.get("stat").and_then(Value::as_array);
    let Some([row]) = rows.map(Vec::as_slice) else {
        return Err(Error::new(
            "the file store's answer does not match the question",
        ));
    };
    let stored = row.get("stored").and_then(Value::as_bool).unwrap_or(false);
    Ok((stored && text(row, "kind") == "file").then(|| number(row, "size")))
}

/// The file at a path of an account's files. None: there is none (or it is a folder).
pub async fn resolve(account: &str, path: &str) -> Result<Option<Found>> {
    let (data, _) = ask(format!("query {{ resolve(account: {}, folder: \"\", path: {}) {{ kind handle contentType encoding }} }}", quoted(account), quoted(path)), None).await?;
    Ok(data
        .get("resolve")
        .filter(|found| !found.is_null() && text(found, "kind") == "file")
        .map(|found| Found {
            handle: text(found, "handle"),
            content_type: text(found, "contentType"),
            encoding: text(found, "encoding"),
        }))
}

/// For each place (an account, a path of its files): the content id of
/// the file or folder there; none: nothing is there. ONE request, the
/// answers in the order of the places. At most 64 (the query service's
/// limit; the caller holds to `api::apps::MAX_PLACES`). What the
/// store answers is checked: an answer for each place, each a content id
/// or nothing; anything else is a fault of the whole answer.
pub async fn ids(places: &[(String, String)]) -> Result<Vec<Option<Cid>>> {
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<String> = places
        .iter()
        .map(|(account, path)| format!("{{account: {}, path: {}}}", quoted(account), quoted(path)))
        .collect();
    let (data, _) = ask(
        format!("query {{ ids(places: [{}]) }}", list.join(", ")),
        None,
    )
    .await?;
    let answers = data
        .get("ids")
        .and_then(Value::as_array)
        .filter(|answers| answers.len() == places.len())
        .ok_or_else(|| Error::new("the file store's answer does not match the question"))?;
    answers
        .iter()
        .map(|answer| match answer {
            Value::Null => Ok(None),
            other => other
                .as_str()
                .and_then(Cid::parse)
                .map(Some)
                .ok_or_else(|| {
                    Error::new("the file store named a file by something that is not a content id")
                }),
        })
        .collect()
}

/// An account's website, as the store has it: two content ids in the
/// form the pql door gives them, each empty where there is none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    /// The folder KEPT at `/site` of the account's files.
    pub kept: String,
    /// The folder the account's own address SHOWS: the one its code entry
    /// names, where the store holds that folder as published.
    pub shown: String,
}

/// The text of [`site`]'s question: both fields are the pql door's
/// (`query-service/src/apps.rs`, where a test holds this text to the
/// door's schema).
pub fn site_question(account: &str) -> String {
    format!(
        "query {{ ids(places: [{{account: {account}, path: \"/site\"}}]) siteShown(account: {account}) }}",
        account = quoted(account)
    )
}

/// What `account`'s website is kept as and shown as, in ONE question (as
/// of `at_least` or later, if given). What is shown is read from no path.
/// An answer that is not the two ids (each a content id, or nothing) is a
/// fault of the whole answer.
pub async fn site(account: &str, at_least: Option<u32>) -> Result<Site> {
    let (data, _) = ask(site_question(account), at_least).await?;
    let id = |answer: Option<&Value>| match answer {
        Some(Value::Null) => Some(String::new()),
        Some(Value::String(id)) if Cid::parse(id).is_some() => Some(id.clone()),
        _ => None,
    };
    let kept = data
        .get("ids")
        .and_then(Value::as_array)
        .filter(|answers| answers.len() == 1)
        .and_then(|answers| id(answers.first()));
    match (kept, id(data.get("siteShown"))) {
        (Some(kept), Some(shown)) => Ok(Site { kept, shown }),
        _ => Err(Error::new(
            "the file store's answer does not match the question",
        )),
    }
}

pub struct Price {
    pub billed: bool,
    pub cost: String,
}

/// What a stored row is billed as: the node's rule
/// (gofractally/psibase#2509), the same on every network, so nothing is
/// asked of the node.
pub fn rows() -> core::cost::Rows {
    core::cost::Rows {
        cost: psibase::storage_cost,
    }
}

/// The estimated price, now, of an upload that keeps `kept` billed bytes
/// and holds `held` more from one transaction to a later one.
pub async fn upload_price(kept: u64, held: u64) -> Result<Price> {
    let (data, _) = ask(
        format!("query {{ uploadPrice(kept: {kept}, held: {held}) {{ billed cost }} }}"),
        None,
    )
    .await?;
    let price = data.get("uploadPrice").cloned().unwrap_or_default();
    Ok(Price {
        billed: price
            .get("billed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        cost: text(&price, "cost"),
    })
}

pub async fn unpin_estimate(account: &str, path: &str) -> Result<Option<Cost>> {
    let (data, _) = ask(
        format!(
            "query {{ unpinEstimate(account: {}, path: {}) {{ bytes complete billed refund }} }}",
            quoted(account),
            quoted(path)
        ),
        None,
    )
    .await?;
    Ok(data
        .get("unpinEstimate")
        .filter(|found| !found.is_null())
        .map(|found| Cost {
            bytes: number(found, "bytes"),
            billed: found
                .get("billed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            amount: text(found, "refund"),
            complete: found
                .get("complete")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }))
}

// ---- an app's folder (the pql door: `query-service/src/apps.rs`) ----

use crate::api::apps::{tier, AppFolder};

const APP_FIELDS: &str = "app granted quota used byDefault ended";

/// A number that may come as a number or, where it is 64 bits wide, as its digits.
fn wide(value: &Value, name: &str) -> u64 {
    match value.get(name) {
        Some(Value::String(digits)) => digits.parse().unwrap_or_default(),
        Some(other) => other.as_u64().unwrap_or_default(),
        None => 0,
    }
}

fn app_folder_of(row: &Value) -> AppFolder {
    let flag = |name: &str| row.get(name).and_then(Value::as_bool).unwrap_or(false);
    AppFolder {
        app: text(row, "app"),
        granted: flag("granted"),
        quota: wide(row, "quota"),
        used: wide(row, "used"),
        by_default: flag("byDefault"),
        ended: flag("ended"),
        tier: tier::FILES,
    }
}

/// `app`'s folder in `user`'s files and its grant, as the chain has them now.
pub async fn app_folder(user: &str, app: &str) -> Result<AppFolder> {
    let (data, _) = ask(
        format!(
            "query {{ appFolder(user: {}, app: {}) {{ {APP_FIELDS} }} }}",
            quoted(user),
            quoted(app)
        ),
        None,
    )
    .await?;
    match data.get("appFolder").filter(|row| !row.is_null()) {
        Some(row) => Ok(app_folder_of(row)),
        None => Err(Error::new(
            "the file store did not say what that app may keep",
        )),
    }
}

/// Every app with a folder or a grant in `user`'s files.
pub async fn app_folders(user: &str) -> Result<Vec<AppFolder>> {
    let (data, _) = ask(
        format!(
            "query {{ appFolders(user: {}) {{ {APP_FIELDS} }} }}",
            quoted(user)
        ),
        None,
    )
    .await?;
    Ok(data
        .get("appFolders")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(app_folder_of).collect())
        .unwrap_or_default())
}
