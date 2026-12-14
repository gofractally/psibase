//! PsiTube's client plugin: `psitube`'s `/client/client-plugin.wasm`.
//!
//! It asks its own service through the person's own node and keeps
//! nothing. EVERY CALL IS GATED (`own_page`): this app's own page or the
//! person's own terminal. The query text and the reading of an answer
//! are here and nowhere else: an answer that is not what was asked for
//! is an error, never a guess.

pub use psitube_client_api as api;

use api::{ApiHandler, Cut, HostAt, NewVideo, Playing, Stored, Video, Videos, CID_LEN, LIST, MAX_HOSTS, MAX_PAGE, MAX_TITLE, PUBLIC, SIGNED_IN};
use psibase_client_plugin::{envelope, host, kind, rt, Error, Remote, Result};
use psitube_core::VideoManifest;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use xfiles_client::store::{Moved, Outside, Store};
use xfiles_wire as wire;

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

// ---- a video's bytes ----

/// A video `play` opened: where its blocks are, and THE CHECKED MANIFEST,
/// which says every id `block` may answer.
struct Opened {
    owner: String,
    host: String,
    domain: String,
    manifest_id: Vec<u8>,
    manifest: VideoManifest,
}

/// At most this many videos are open at once in one page's life (the oldest goes).
const MAX_OPENED: usize = 8;
/// A session is the host's for thirty minutes: one older than twenty is not used again.
const KEPT_MS: u64 = 20 * 60 * 1000;

/// What `upload_block` stored for one person at one host and no root names yet.
#[derive(Default)]
struct Draft {
    /// id -> the block's size.
    stored: BTreeMap<Vec<u8>, u64>,
    /// The blocks among them that are manifests: id and bytes.
    manifests: Vec<(Vec<u8>, Vec<u8>)>,
}

thread_local! {
    /// (the person, the host's account) -> the upload in hand.
    static DRAFTS: RefCell<BTreeMap<(String, String), Draft>> = const { RefCell::new(BTreeMap::new()) };
    /// (the person, the video) -> what `play` opened, the oldest first.
    static OPENED: RefCell<Vec<((String, u64), Rc<Opened>)>> = const { RefCell::new(Vec::new()) };
    /// (the person, the domain) -> an open session and when it was opened.
    static SESSIONS: RefCell<BTreeMap<(String, String), (Rc<Store<Outside>>, u64)>> = const { RefCell::new(BTreeMap::new()) };
}

async fn session(user: &str, domain: &str) -> Result<Rc<Store<Outside>>> {
    let at = (user.to_string(), domain.to_string());
    let kept = SESSIONS.with(|s| s.borrow().get(&at).filter(|(_, opened)| rt::now_ms().saturating_sub(*opened) < KEPT_MS).map(|(store, _)| store.clone()));
    if let Some(store) = kept {
        return Ok(store);
    }
    let store = Rc::new(Store::open(domain, Outside).await?);
    SESSIONS.with(|s| s.borrow_mut().insert(at, (store.clone(), rt::now_ms())));
    Ok(store)
}

/// (A session a call failed with is not used again: the next call opens one anew.)
fn forget(user: &str, domain: &str) {
    SESSIONS.with(|s| s.borrow_mut().remove(&(user.to_string(), domain.to_string())));
}

fn opened(user: &str, video: u64) -> Option<Rc<Opened>> {
    OPENED.with(|o| o.borrow().iter().find(|(key, _)| key.0 == user && key.1 == video).map(|(_, opened)| opened.clone()))
}

/// Reads the video's manifest from the first of its hosts that is a
/// registered host with a domain, answers as that host, and has it.
/// WHAT THE RECORD SAYS OF A HOST IS THE OWNER'S WORD: the session is
/// opened only with the node the registry's key verifies
/// (`Store::open`), and that node must be the account the record names.
async fn open_video(user: &str, record: &Video) -> Result<Opened> {
    let mut why = Error::new("the video names no host");
    for account in &record.hosts {
        let Some(row) = hosts_client_api::api::Proxy(Remote::new(hosts_client_api::SERVICE)).host(account.clone()).await? else {
            why = Error::new(format!("{account} is not a registered host"));
            continue;
        };
        let Some(domain) = row.domains.first() else {
            why = Error::new(format!("{account} has registered no domain"));
            continue;
        };
        let read = async {
            let store = session(user, domain).await?;
            if store.host != *account {
                return Err(Error::of(xfiles_client::store::kind::NOT_VERIFIED, format!("the node at {domain} is {}, not {account}", store.host)));
            }
            store.read_block(&record.owner, api::SERVICE, &record.manifest).await
        };
        match read.await {
            Ok(bytes) => {
                let manifest = psitube_core::open(&record.manifest, &bytes).map_err(Error::new)?;
                return Ok(Opened { owner: record.owner.clone(), host: account.clone(), domain: domain.clone(), manifest_id: record.manifest.clone(), manifest });
            }
            Err(error) => {
                forget(user, domain);
                why = error;
            }
        }
    }
    Err(why)
}

/// A registered host's row with its first domain. None: not a host, or it has no domain.
async fn host_at(account: &str) -> Result<Option<HostAt>> {
    let row = hosts_client_api::api::Proxy(Remote::new(hosts_client_api::SERVICE)).host(account.to_string()).await?;
    Ok(row.and_then(|row| row.domains.first().map(|domain| HostAt { account: account.to_string(), domain: domain.clone() })))
}

/// ONE OF THE ACCOUNT'S OWN HOSTS, by the registry's list for the account: a video is kept only there.
async fn own_host(host: &str) -> Result<HostAt> {
    // ("": the signed-in account's own list.)
    let mine = hosts_client_api::api::Proxy(Remote::new(hosts_client_api::SERVICE)).hosts_of(String::new()).await?;
    if !mine.iter().any(|one| one == host) {
        return Err(Error::new(format!("{host} is not one of your hosts")));
    }
    host_at(host).await?.ok_or_else(|| Error::new(format!("{host} is not a registered host with a domain")))
}

/// Whose upload to which host: what one account stored is not another's to adopt.
/// Stores one block of `user`'s upload at `host` and notes it in the draft.
async fn store_block(user: &str, host: &str, bytes: Vec<u8>) -> Result<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > psitube_core::MAX_BLOCK as usize {
        return Err(Error::new(format!("a block is at most {} bytes", psitube_core::MAX_BLOCK)));
    }
    let key = draft_of(user, host);
    if DRAFTS.with(|d| d.borrow().get(&key).is_some_and(|draft| draft.stored.len() >= api::MAX_UPLOAD_BLOCKS)) {
        return Err(Error::new(format!("an upload holds at most {} blocks", api::MAX_UPLOAD_BLOCKS)));
    }
    let at = own_host(host).await?;
    let store = session_as(user, &at).await?;
    let cid = match store.put(&bytes).await {
        Ok(cid) => cid,
        Err(error) => {
            forget(user, &at.domain);
            return Err(error);
        }
    };
    DRAFTS.with(|d| {
        let mut d = d.borrow_mut();
        let draft = d.entry(key).or_default();
        draft.stored.insert(cid.clone(), bytes.len() as u64);
        if psitube_core::open(&cid, &bytes).is_ok() && !draft.manifests.iter().any(|(id, _)| *id == cid) {
            draft.manifests.push((cid.clone(), bytes));
        }
    });
    Ok(cid)
}

fn draft_of(user: &str, host: &str) -> (String, String) {
    (user.to_string(), host.to_string())
}

/// The session with `at`, which must be the host the registry names.
async fn session_as(user: &str, at: &HostAt) -> Result<Rc<Store<Outside>>> {
    let store = session(user, &at.domain).await?;
    if store.host != at.account {
        forget(user, &at.domain);
        return Err(Error::of(xfiles_client::store::kind::NOT_VERIFIED, format!("the node at {} is {}, not {}", at.domain, store.host, at.account)));
    }
    Ok(store)
}

impl ApiHandler for PsiTube {
    async fn my_hosts(&self) -> Result<Vec<HostAt>> {
        own_page()?;
        let mut out = Vec::new();
        for account in hosts_client_api::api::Proxy(Remote::new(hosts_client_api::SERVICE)).hosts_of(String::new()).await? {
            out.extend(host_at(&account).await?);
        }
        Ok(out)
    }

    async fn where_kept(&self, video: u64) -> Result<Vec<HostAt>> {
        own_page()?;
        let record = read_video(video, &host::query(video_query(video)).await?)?.ok_or_else(|| Error::new("no such video that you may watch"))?;
        let mut out = Vec::new();
        for account in &record.hosts {
            out.extend(host_at(account).await?);
        }
        Ok(out)
    }

    async fn upload_block(&self, host: String, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let user = own_page()?;
        store_block(&user, &host, bytes).await
    }

    async fn upload_manifest(&self, host: String, cut: Cut) -> Result<Vec<u8>> {
        let user = own_page()?;
        // EACH SEGMENT'S SIZE IS WHAT WAS STORED IN THIS UPLOAD: an id that was not is refused, and nothing is stored.
        let sizes = DRAFTS.with(|d| d.borrow().get(&draft_of(&user, &host)).map(|draft| draft.stored.clone())).unwrap_or_default();
        let stored = |id: &[u8]| -> Result<([u8; 36], u64)> {
            let (id, size) = sizes.get_key_value(id).ok_or_else(|| Error::new("the cut names a block that was not stored in this upload"))?;
            // (What the store answered for a block it took: a content id, 36 bytes.)
            let mut cid = [0u8; 36];
            cid.copy_from_slice(id);
            Ok((cid, *size))
        };
        let mut segments = Vec::with_capacity(cut.segments.len());
        for piece in &cut.segments {
            let (cid, size) = stored(&piece.cid)?;
            segments.push(psitube_core::Segment { cid, bytes: size as u32, duration_ms: piece.duration_ms });
        }
        let rendition = psitube_core::Rendition { codecs: cut.codecs, width: cut.width, height: cut.height, bandwidth: psitube_core::peak(&segments), init: stored(&cut.init)?.0, segments };
        let block = psitube_core::pack(&VideoManifest { version: psitube_core::VERSION, renditions: vec![rendition] }).map_err(Error::new)?;
        store_block(&user, &host, block).await
    }

    async fn upload_adopt(&self, host: String, read: u8) -> Result<Stored> {
        let user = own_page()?;
        if read != SIGNED_IN && read != LIST {
            return Err(Error::new("a video is published for anyone signed in, or for nobody else yet"));
        }
        let key = draft_of(&user, &host);
        let (manifest_id, manifest, sizes) = DRAFTS.with(|d| {
            let d = d.borrow();
            let draft = d.get(&key).ok_or_else(|| Error::new("nothing was stored there to adopt"))?;
            let [(id, bytes)] = draft.manifests.as_slice() else {
                return Err(Error::new(format!("one manifest is adopted with its blocks: {} were stored", draft.manifests.len())));
            };
            let manifest = psitube_core::open(id, bytes).map_err(Error::new)?;
            Ok((id.clone(), manifest, draft.stored.clone()))
        })?;
        // EVERY BLOCK THE MANIFEST NAMES WAS STORED IN THIS UPLOAD; what it does not name is not adopted.
        let mut adopt = vec![manifest_id.clone()];
        for rendition in &manifest.renditions {
            for id in psitube_core::named(rendition) {
                if !sizes.contains_key(id.as_slice()) {
                    return Err(Error::new("the manifest names a block that was not stored"));
                }
                if !adopt.iter().any(|one| one[..] == id[..]) {
                    adopt.push(id.to_vec());
                }
            }
        }
        let added: u64 = adopt.iter().map(|id| sizes[id]).sum();
        let at = own_host(&host).await?;
        // (A root order needs the root as it is now: a store of this call's own. THAT THE NODE AT THE DOMAIN IS THIS
        // HOST was checked when each block was stored, `session_as`: there is no draft at a host that failed it.)
        let mut store = Store::open(&at.domain, Outside).await?;
        // What the account said it keeps there before this video (its last root order; none: nothing).
        let before = store.root().await?;
        let (had_bytes, had_files) = if before.ack.is_empty() {
            (0, 0)
        } else {
            let ack: wire::RootAck = psio::from_pssz(&before.ack).map_err(|_| Error::new("the host's answer about your root is not one"))?;
            (ack.root.bytes, ack.root.files)
        };
        // WHO MAY READ THEM. For nobody else yet the order says nothing: a block with no share is its owner's alone.
        let shares: Vec<wire::Share> = if read == SIGNED_IN { vec![wire::Share { read, readers: Vec::new(), cids: adopt.clone() }] } else { Vec::new() };
        // THE ROOT IS THE NEWEST VIDEO'S MANIFEST; earlier videos stay adopted (nothing is released here).
        match store.move_root(&manifest_id, had_bytes + added, had_files + 1, &adopt, &[], &shares).await? {
            Moved::Taken(_) => {}
            Moved::Stale => return Err(Error::new("another device changed what you keep there: try again")),
            Moved::NotStored(missing) => return Err(Error::new(format!("the host no longer has {} of the blocks: store them again", missing.len()))),
            Moved::Mismatch => return Err(Error::new("what the host keeps for you is not what this device knew: open your files there first")),
        }
        DRAFTS.with(|d| d.borrow_mut().remove(&key));
        let first = &manifest.renditions[0];
        Ok(Stored {
            manifest: manifest_id,
            duration_ms: psitube_core::duration_ms(first).min(u32::MAX as u64) as u32,
            width: first.width,
            height: first.height,
            bytes: psitube_core::media_bytes(first),
            blocks: adopt.len() as u32,
        })
    }

    async fn upload_cancel(&self, host: String) -> Result<()> {
        let user = own_page()?;
        DRAFTS.with(|d| d.borrow_mut().remove(&draft_of(&user, &host)));
        Ok(())
    }

    async fn play(&self, video: u64, origin: String) -> Result<Playing> {
        let user = own_page()?;
        let record = read_video(video, &host::query(video_query(video)).await?)?.ok_or_else(|| Error::new("no such video that you may watch"))?;
        let found = open_video(&user, &record).await?;
        let playlist = psitube_core::playlist(&found.manifest, 0, &origin).map_err(Error::new)?;
        let rendition = &found.manifest.renditions[0];
        let playing = Playing {
            playlist,
            host: found.host.clone(),
            domain: found.domain.clone(),
            segments: rendition.segments.len() as u32,
            bytes: psitube_core::media_bytes(rendition),
        };
        OPENED.with(|o| {
            let mut o = o.borrow_mut();
            o.retain(|(key, _)| !(key.0 == user && key.1 == video));
            if o.len() >= MAX_OPENED {
                o.remove(0);
            }
            o.push(((user, video), Rc::new(found)));
        });
        Ok(playing)
    }

    async fn block(&self, video: u64, cid: Vec<u8>) -> Result<Vec<u8>> {
        let user = own_page()?;
        let found = opened(&user, video).ok_or_else(|| Error::new("the video is not open: play it first"))?;
        // ONLY WHAT THE CHECKED MANIFEST NAMES (bound 5): no other id is asked of any host for a page.
        if !psitube_core::names(&found.manifest, &cid) {
            return Err(Error::new("not a block of this video"));
        }
        let store = session(&user, &found.domain).await?;
        // (Checked there to be the block the id names: bound 2.)
        let read = store.read_block(&found.owner, api::SERVICE, &cid).await;
        if read.is_err() {
            forget(&user, &found.domain);
        }
        read
    }

    async fn swarm_pass(&self, video: u64) -> Result<String> {
        let user = own_page()?;
        let found = opened(&user, video).ok_or_else(|| Error::new("the video is not open: play it first"))?;
        let store = session(&user, &found.domain).await?;
        let pass = store.swarm_pass(&found.manifest_id).await;
        if pass.is_err() {
            forget(&user, &found.domain);
        }
        pass
    }

    async fn settings_read(&self) -> Result<Option<Vec<u8>>> {
        own_page()?;
        ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE)).app_read(api::SETTINGS_FILE.to_string()).await
    }

    async fn settings_write(&self, bytes: Vec<u8>) -> Result<()> {
        own_page()?;
        if bytes.is_empty() || bytes.len() > api::MAX_SETTINGS {
            return Err(Error::new(format!("the sealed settings are at most {} bytes", api::MAX_SETTINGS)));
        }
        // (Files asks the person, once, whether PsiTube may keep files for the account: no time of the plugin's.)
        ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE).timeout(0)).app_write(api::SETTINGS_FILE.to_string(), bytes).await
    }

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
