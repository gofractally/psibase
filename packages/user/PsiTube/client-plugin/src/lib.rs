//! PsiTube's client plugin: `psitube`'s `/client/client-plugin.wasm`.
//!
//! It asks its own service through the person's own node and keeps
//! nothing. EVERY CALL IS GATED (`own_page`): this app's own page or the
//! person's own terminal. The query text and the reading of an answer
//! are here and nowhere else: an answer that is not what was asked for
//! is an error, never a guess.

pub use psitube_client_api as api;

use api::{ApiHandler, NewVideo, Video, Videos, CID_LEN, LIST, MAX_HOSTS, MAX_PAGE, MAX_TITLE, PUBLIC};
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use serde_json::Value;

struct PsiTube;

/// Only `a-z`, `0-9`, `-`: what an account's name is made of.
pub fn is_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 18
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// WHO MAY CALL: the page of this app itself (a terminal's `call` and
/// this app's terminal view come as its own page). Never a plugin, and
/// never another app's page.
pub fn may_call(origin: &str, sender: &str, service: &str) -> bool {
    origin == service && envelope::is_view(sender) && envelope::app_of(sender) == service
}

fn own_page() -> Result<String> {
    if !may_call(&host::origin(), &host::sender(), &host::service()) {
        return Err(Error::new("PsiTube's own page only"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn named(name: &str) -> Result<&str> {
    if is_account(name) {
        Ok(name)
    } else {
        Err(Error::new(format!("{name:?} is not an account name")))
    }
}

fn number_of(name: &str) -> Result<u64> {
    Some(name)
        .filter(|name| is_account(name))
        .map(psibase_names::account_number_from_str)
        .filter(|n| *n != 0)
        .ok_or_else(|| Error::new(format!("{name:?} is not an account name")))
}

/// Whether 36 bytes are a RAW block's content id.
pub fn raw_id(cid: &[u8]) -> bool {
    cid.len() == CID_LEN && cid[..4] == [1, 0x55, 0x12, 0x20]
}

fn optional_block(cid: &[u8], what: &str) -> Result<()> {
    if cid.is_empty() || raw_id(cid) {
        Ok(())
    } else {
        Err(Error::new(format!("the {what} is a raw block's content id, or empty")))
    }
}

fn title_of(title: &str) -> Result<&str> {
    if title.trim().is_empty() {
        Err(Error::new("a video has a title"))
    } else if title.len() > MAX_TITLE {
        Err(Error::new(format!("a title is at most {MAX_TITLE} bytes")))
    } else if title.chars().any(char::is_control) {
        Err(Error::new("a title is one line of text"))
    } else {
        Ok(title)
    }
}

fn level_of(read: u8) -> Result<u8> {
    if (PUBLIC..=LIST).contains(&read) {
        Ok(read)
    } else {
        Err(Error::new("read is 1 (anyone), 2 (anyone signed in) or 3 (listed)"))
    }
}

// ---- the actions' packed arguments ----

/// `publish(video)`. What only the chain can say (the four hours) is the service's to refuse.
pub fn publish_action(video: &NewVideo) -> Result<Vec<u8>> {
    let manifest: [u8; CID_LEN] = Some(&video.manifest[..])
        .filter(|cid| raw_id(cid))
        .and_then(|cid| cid.try_into().ok())
        .ok_or_else(|| Error::new("the manifest is a raw block's content id"))?;
    optional_block(&video.thumbnail, "thumbnail")?;
    optional_block(&video.description, "description")?;
    if video.hosts.is_empty() || video.hosts.len() > MAX_HOSTS {
        return Err(Error::new("a video is kept at one to four hosts"));
    }
    let hosts = video.hosts.iter().map(|host| number_of(host)).collect::<Result<Vec<u64>>>()?;
    if hosts.iter().enumerate().any(|(i, host)| hosts[..i].contains(host)) {
        return Err(Error::new("each host is named once"));
    }
    if video.duration_ms == 0 || video.width == 0 || video.height == 0 || video.bytes == 0 {
        return Err(Error::new("a video has a length, a size and bytes"));
    }
    Ok(psio::to_pssz(&((
        title_of(&video.title)?.to_string(),
        manifest,
        video.thumbnail.clone(),
        video.description.clone(),
        hosts,
        video.duration_ms,
        video.width,
        video.height,
        video.bytes,
        level_of(video.read)?,
    ),)))
}

/// `edit(id, title, thumbnail, description, read)`.
pub fn edit_action(id: u64, title: &str, thumbnail: &[u8], description: &[u8], read: u8) -> Result<Vec<u8>> {
    optional_block(thumbnail, "thumbnail")?;
    optional_block(description, "description")?;
    Ok(psio::to_pssz(&(
        id,
        title_of(title)?.to_string(),
        thumbnail.to_vec(),
        description.to_vec(),
        level_of(read)?,
    )))
}

/// `remove(id)`.
pub fn remove_action(id: u64) -> Vec<u8> {
    psio::to_pssz(&(id,))
}

// ---- the queries and their answers ----

const FIELDS: &str = "id owner title manifest thumbnail description hosts durationMs width height bytes read published";

fn before_text(before: u64) -> String {
    if before == 0 {
        String::new()
    } else {
        before.to_string()
    }
}

pub fn video_query(id: u64) -> String {
    format!("query {{ video(id: \"{id}\") {{ {FIELDS} }} }}")
}

pub fn channel_query(owner: &str, before: u64) -> Result<String> {
    Ok(format!(
        "query {{ channel(owner: \"{}\", before: \"{}\") {{ videos {{ {FIELDS} }} hasNextPage endCursor }} }}",
        named(owner)?,
        before_text(before)
    ))
}

pub fn latest_query(before: u64) -> String {
    format!(
        "query {{ latest(before: \"{}\") {{ videos {{ {FIELDS} }} hasNextPage endCursor }} }}",
        before_text(before)
    )
}

fn bad(what: &str) -> Error {
    Error::new(format!("PsiTube's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value.get("errors").and_then(|errors| errors.as_array()).filter(|errors| !errors.is_empty()) {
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
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok()).collect()
}

fn decimal(row: &Value, name: &str) -> Result<u64> {
    row[name]
        .as_str()
        .filter(|text| !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit()))
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

fn number<T: TryFrom<u64>>(row: &Value, name: &str) -> Result<T> {
    row[name].as_u64().and_then(|n| T::try_from(n).ok()).ok_or_else(|| bad(&format!("{name} is not a number")))
}

fn block_in(row: &Value, name: &str, required: bool) -> Result<Vec<u8>> {
    row[name]
        .as_str()
        .and_then(unhex)
        .filter(|cid| raw_id(cid) || (!required && cid.is_empty()))
        .ok_or_else(|| bad(&format!("{name} is not a raw block's content id")))
}

/// A record as the service answered it, EVERY MEMBER CHECKED: a page is
/// handed nothing it would have to check again.
fn video_of(row: &Value) -> Result<Video> {
    let account = |value: &Value, what: &str| {
        value.as_str().filter(|text| is_account(text)).map(str::to_string).ok_or_else(|| bad(&format!("{what} is not an account's name")))
    };
    let hosts = row["hosts"]
        .as_array()
        .filter(|hosts| !hosts.is_empty() && hosts.len() <= MAX_HOSTS)
        .ok_or_else(|| bad("hosts is not one to four accounts"))?
        .iter()
        .map(|host| account(host, "a host"))
        .collect::<Result<Vec<_>>>()?;
    let title = row["title"].as_str().ok_or_else(|| bad("title is not text"))?;
    let video = Video {
        id: decimal(row, "id")?,
        owner: account(&row["owner"], "owner")?,
        title: title_of(title).map_err(|_| bad("a title that is not one"))?.to_string(),
        manifest: block_in(row, "manifest", true)?,
        thumbnail: block_in(row, "thumbnail", false)?,
        description: block_in(row, "description", false)?,
        hosts,
        duration_ms: number(row, "durationMs")?,
        width: number(row, "width")?,
        height: number(row, "height")?,
        bytes: decimal(row, "bytes")?,
        read: level_of(number(row, "read")?).map_err(|_| bad("read is not a level"))?,
        published: number(row, "published")?,
    };
    if video.id == 0 || video.duration_ms == 0 || video.width == 0 || video.height == 0 {
        return Err(bad("a video with no id, length or size"));
    }
    Ok(video)
}

/// The record of an answer to [`video_query`] for `id`.
pub fn read_video(id: u64, answer: &str) -> Result<Option<Video>> {
    let data = data(answer)?;
    let row = &data["video"];
    if row.is_null() {
        return Ok(None);
    }
    let video = video_of(row)?;
    if video.id != id {
        return Err(bad("not the video that was asked for"));
    }
    Ok(Some(video))
}

/// A page of an answer to [`channel_query`] (`owner`: whose) or
/// [`latest_query`] (`owner` None) asked with `before`: every video is
/// older than `before`, of the channel asked about, and the list goes
/// from newer to older.
pub fn read_videos(field: &str, owner: Option<&str>, before: u64, answer: &str) -> Result<Videos> {
    let data = data(answer)?;
    let page = &data[field];
    let videos = page["videos"].as_array().ok_or_else(|| bad("videos is not a list"))?.iter().map(video_of).collect::<Result<Vec<_>>>()?;
    if videos.len() > MAX_PAGE {
        return Err(bad("more videos than a page holds"));
    }
    let mut last = if before == 0 { u64::MAX } else { before };
    for video in &videos {
        if video.id >= last {
            return Err(bad("videos out of order, or not before what was asked"));
        }
        if owner.is_some_and(|owner| owner != video.owner) {
            return Err(bad("a video of a channel that was not asked about"));
        }
        last = video.id;
    }
    let more = page["hasNextPage"].as_bool().ok_or_else(|| bad("hasNextPage is missing"))?;
    let next = if more { decimal(page, "endCursor")? } else { 0 };
    if more && (next == 0 || next > last) {
        return Err(bad("a next page that does not go on from this one"));
    }
    Ok(Videos { videos, next })
}

/// One action of the service, shown to the person, signed, pushed.
async fn act(method: &str, data: Vec<u8>) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    Ok(transaction.submit().await?.id)
}

impl ApiHandler for PsiTube {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn video(&self, id: u64) -> Result<Option<Video>> {
        own_page()?;
        read_video(id, &host::query(video_query(id)).await?)
    }

    async fn channel(&self, owner: String, before: u64) -> Result<Videos> {
        let user = own_page()?;
        let owner = if owner.is_empty() { user } else { owner };
        read_videos("channel", Some(&owner), before, &host::query(channel_query(&owner, before)?).await?)
    }

    async fn latest(&self, before: u64) -> Result<Videos> {
        own_page()?;
        read_videos("latest", None, before, &host::query(latest_query(before)).await?)
    }

    async fn publish(&self, video: NewVideo) -> Result<String> {
        own_page()?;
        act("publish", publish_action(&video)?).await
    }

    async fn edit(&self, id: u64, title: String, thumbnail: Vec<u8>, description: Vec<u8>, read: u8) -> Result<String> {
        own_page()?;
        act("edit", edit_action(id, &title, &thumbnail, &description, read)?).await
    }

    async fn remove(&self, id: u64) -> Result<String> {
        own_page()?;
        act("remove", remove_action(id)).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&PsiTube, &m.method, &m.body).await
    },
}
