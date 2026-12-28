//! The files of the device, pulled through the host (`api::local` says
//! what; this is how), and the app's commands.
//!
//! The plugin holds, for each file the user chose, the HANDLE the host
//! gave for it (never a path), and three queues of work: files to hash,
//! files to send, files to keep on the device. `work` does ONE bounded
//! piece of the first there is (a piece of a file hashed; one transaction
//! of chunks; a few chunks written) and says whether more remains: the
//! view (or a command) asks again. So every transaction is made while a
//! request of the user's own view is being served (the host knows whose
//! terminal a question about it belongs to), and no call waits long.
//!
//! Nothing here outlives the plugin: a handle is the host's session's.
//! An upload that was begun before the plugin started again is still in
//! its table, but its file must be chosen again.

use crate::api::local::{events, ApiHandler as LocalHandler, Chosen, Estimate};
use crate::api::{state, tier, ApiHandler, Cost, Download, TreeFile};
use crate::{
    account_of, clean, is_users, node, own_view, signed_in, Files, UploadChunks, UploadRow,
};
use ipfs_core::Cid;
use ipfs_core::{self as core, CHUNK};
use psibase_client_plugin::command::Progress;
use psibase_client_plugin::host::{self, PickOptions};
use psibase_client_plugin::{Error, Notify, Result, Table};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};

/// How much of a file is read at a time to be hashed.
const PIECE: u64 = 2 << 20;
/// How many chunks of a file being kept are written in one piece of work.
const CHUNKS_PER_STEP: u32 = 2;

/// A file the user chose: the host's handle for it, and, for a file of a
/// chosen folder, the folder's place in the user's files and the file's
/// path in that folder.
#[derive(Clone)]
struct File {
    handle: u64,
    name: String,
    size: u64,
    tree: Option<(String, String)>,
}

/// A file being kept on the device.
struct Keeping {
    download: Download,
    handle: u64,
    name: String,
    next: u32,
    /// The bytes written so far: where the next go. (Of a file stored
    /// compressed these are the file's own bytes, not the stored ones.)
    written: u64,
}

/// The command that is running.
enum Job {
    /// `phase` 0: its files are being hashed; 1: sent.
    Upload {
        uploads: Vec<String>,
        phase: u8,
        what: String,
    },
    Download,
}

#[derive(Default)]
struct State {
    files: BTreeMap<String, File>,
    hashing: VecDeque<(String, u64)>,
    sending: VecDeque<String>,
    keeping: VecDeque<Keeping>,
    working: bool,
    job: Option<Job>,
}

thread_local! {
    static LOCAL: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    LOCAL.with(|s| f(&mut s.borrow_mut()))
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// What a piece of work came to, for whoever reads lines.
struct Line {
    text: String,
    failed: bool,
    /// For the view too (`said`); an upload's own progress is in its row.
    said: bool,
}

pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A host without the file services says "no such method": in words.
fn no_files(error: Error) -> Error {
    if error.is_unknown_method() {
        return Error::new("this client cannot choose files of the device for an app yet");
    }
    error
}

fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// A place in an account's files as a person writes it: `@bob/site/img`,
/// `@me/docs`, or a path of the user's own (`/docs`, `docs`).
fn place(text: &str) -> Result<(String, String)> {
    let (account, path) = match text.strip_prefix('@') {
        Some(rest) => rest.split_once('/').unwrap_or((rest, "")),
        None => ("", text),
    };
    let account = if account == "me" { "" } else { account };
    Ok((account_of(account)?, clean(path)?))
}

fn shown(account: &str, path: &str) -> String {
    format!("@{account}{}", if path == "/" { "" } else { path })
}

/// The names in a folder of an account's files; none: there is no such folder.
async fn names_in(account: &str, path: &str) -> Result<Option<Vec<crate::api::Entry>>> {
    let mut entries = Vec::new();
    let mut after = String::new();
    for _ in 0..36 {
        let Some(page) = node::folder(account, path, &after, None).await? else {
            return Ok(None);
        };
        entries.extend(page.entries);
        if !page.more {
            break;
        }
        after = page.end;
    }
    Ok(Some(entries))
}

async fn choose(to: &str, as_folder: bool, tier: u8) -> Result<Vec<Chosen>> {
    let user = signed_in()?;
    let to = clean(to)?;
    let title = match as_folder {
        true => format!("the folder that becomes {}", shown(&user, &to)),
        false => format!("add to {}", shown(&user, &to)),
    };
    let picked = host::pick_files(PickOptions {
        title,
        multiple: !as_folder,
        files: !as_folder,
        folders: true,
    })
    .await
    .map_err(no_files)?;
    if picked.is_empty() {
        return Ok(Vec::new());
    }
    let there: Vec<String> = match as_folder {
        true => Vec::new(),
        false => names_in(&user, &to)
            .await?
            .unwrap_or_default()
            .into_iter()
            .map(|entry| entry.name)
            .collect(),
    };
    // Where each goes, before anything is begun: a name the store would
    // refuse is refused now.
    let mut plan = Vec::new();
    for file in &picked {
        let (path, tree, top) = match file.path.split_once('/') {
            None => (join(&to, &file.name), None, file.name.as_str()),
            Some((folder, rest)) => {
                core::split_path(rest)
                    .map_err(|fault| Error::new(format!("{}: {fault}", file.path)))?;
                let dest = if as_folder {
                    to.clone()
                } else {
                    clean(&join(&to, folder))?
                };
                (String::new(), Some((dest, rest.to_string())), folder)
            }
        };
        if tree.is_none() {
            clean(&path).map_err(|error| Error::new(format!("{}: {}", file.name, error.text())))?;
        }
        let replaces = !as_folder && there.iter().any(|name| name == top);
        plan.push((path, tree, replaces));
    }
    let mut chosen = Vec::new();
    for (file, (path, tree, replaces)) in picked.into_iter().zip(plan) {
        let upload = Files
            .upload_begin(path.clone(), file.size, tier, file.name.clone())
            .await?;
        let shown_path = tree
            .as_ref()
            .map(|(dest, rest)| join(dest, rest))
            .unwrap_or(path);
        with(|s| {
            s.files.insert(
                upload.clone(),
                File {
                    handle: file.handle,
                    name: file.path.clone(),
                    size: file.size,
                    tree,
                },
            );
            s.hashing.push_back((upload.clone(), 0));
        });
        chosen.push(Chosen {
            upload,
            name: file.path,
            size: file.size,
            path: shown_path,
            replaces,
        });
    }
    Ok(chosen)
}

fn file_of(upload: &str) -> Result<File> {
    with(|s| s.files.get(upload).cloned()).ok_or_else(|| Error::new("this file was chosen before the app started again: cancel this upload and choose the file again"))
}

/// Writes down why an upload's step failed.
async fn record(upload: &str, error: &Error) {
    if let Ok(mut row) = crate::upload_row(upload).await {
        row.upload.error = error.text().to_string();
        let _ = crate::save(&row).await;
    }
}

/// One piece of a chosen file, read from the host and hashed. True: the file is hashed.
async fn hash_piece(upload: &str, offset: u64) -> Result<bool> {
    let file = file_of(upload)?;
    let length = (file.size - offset.min(file.size)).min(PIECE);
    let bytes = if length == 0 {
        Vec::new()
    } else {
        host::read_file(file.handle, offset, length as u32).await?
    };
    if bytes.len() as u64 != length {
        return Err(Error::new("the file changed while it was read"));
    }
    let row = Files.upload_hash(upload.to_string(), bytes).await?;
    if row.state == state::HASHING {
        with(|s| {
            if let Some(front) = s.hashing.front_mut().filter(|(id, _)| id == upload) {
                front.1 = offset + length;
            }
        });
        return Ok(false);
    }
    Ok(true)
}

/// One transaction of a chosen file's upload. True: the file is stored.
async fn send_piece(upload: &str) -> Result<bool> {
    let file = file_of(upload)?;
    let wanted = Files.upload_next(upload.to_string()).await?;
    if wanted.done {
        return Ok(true);
    }
    // (A file stored compressed: the plugin holds what it asked for.)
    let bytes = if wanted.held {
        Vec::new()
    } else {
        host::read_file(file.handle, wanted.offset, wanted.length).await?
    };
    Files
        .upload_send(upload.to_string(), wanted.offset, bytes)
        .await?;
    Ok(false)
}

/// The chosen folder a file was of is put in its place once every file
/// of it is stored (a file whose upload was cancelled is no longer of it).
async fn place_tree(dest: &str) -> Result<Option<usize>> {
    let of_it: Vec<(String, String)> = with(|s| {
        s.files
            .iter()
            .filter_map(|(id, file)| {
                file.tree
                    .as_ref()
                    .filter(|(d, _)| d == dest)
                    .map(|(_, rest)| (id.clone(), rest.clone()))
            })
            .collect()
    });
    let mut files = Vec::new();
    for (id, rest) in &of_it {
        match Table::<UploadRow>::new().get(id).await? {
            Some(row) if row.upload.state == state::DONE => files.push(TreeFile {
                path: rest.clone(),
                handle: row.upload.handle,
                encoding: row.upload.encoding,
            }),
            Some(_) => return Ok(None),
            None => {}
        }
    }
    if files.is_empty() {
        return Ok(None);
    }
    let count = files.len();
    Files.publish(files, dest.to_string()).await?;
    with(|s| {
        for (id, _) in &of_it {
            s.files.remove(id);
        }
    });
    Ok(Some(count))
}

/// One bounded piece of the work there is. The lines it came to, and
/// whether more remains.
async fn work_piece() -> (Vec<Line>, bool) {
    let mut lines = Vec::new();
    let user = host::user();
    if let Some((upload, offset)) = with(|s| s.hashing.front().cloned()) {
        match hash_piece(&upload, offset).await {
            Ok(false) => {}
            Ok(true) => {
                with(|s| s.hashing.retain(|(id, _)| *id != upload));
            }
            Err(error) => {
                with(|s| s.hashing.retain(|(id, _)| *id != upload));
                record(&upload, &error).await;
                let name = with(|s| s.files.get(&upload).map(|file| file.name.clone()))
                    .unwrap_or_default();
                lines.push(Line {
                    text: format!("{name}: {}", error.text()),
                    failed: true,
                    said: false,
                });
            }
        }
    } else if let Some((id, handle, name, next, chunks, size, mut offset)) = with(|s| {
        s.keeping.front().map(|k| {
            (
                k.download.id.clone(),
                k.handle,
                k.name.clone(),
                k.next,
                k.download.chunks,
                k.download.size,
                k.written,
            )
        })
    }) {
        let mut at = next;
        let mut result = Ok(());
        while at < chunks && at < next + CHUNKS_PER_STEP && result.is_ok() {
            // (What a chunk yields is the file's own bytes: of a file
            // stored compressed, not as many as the chunk has.)
            result = async {
                let bytes = Files.download_chunk(id.clone(), at).await?;
                let length = bytes.len() as u64;
                // (One write takes at most `MAX_READ`; a chunk of a compressed file may yield more.)
                if length <= host::MAX_READ as u64 {
                    host::write_file(handle, offset, bytes).await?;
                } else {
                    let mut put = 0u64;
                    for piece in bytes.chunks(host::MAX_READ as usize) {
                        host::write_file(handle, offset + put, piece.to_vec()).await?;
                        put += piece.len() as u64;
                    }
                }
                Ok(length)
            }
            .await
            .map(|length| offset += length);
            if result.is_ok() {
                at += 1;
            }
        }
        if result.is_ok() && at == chunks {
            result = host::finish_file(handle).await;
        }
        // How far it is, in the bytes that are fetched (the stored ones).
        let written = (at as u64 * CHUNK as u64).min(size);
        match result {
            Ok(()) if at == chunks => {
                with(|s| s.keeping.pop_front());
                let _ = Files.download_close(id).await;
                emit().download_changed(name.clone(), size, size, String::new());
                lines.push(Line {
                    text: format!("kept {name}  {}", human(offset)),
                    failed: false,
                    said: false,
                });
            }
            Ok(()) => {
                with(|s| {
                    if let Some(front) = s.keeping.front_mut() {
                        front.next = at;
                        front.written = offset;
                    }
                });
                emit().download_changed(name, written, size, String::new());
            }
            Err(error) => {
                with(|s| s.keeping.pop_front());
                let _ = Files.download_close(id).await;
                emit().download_changed(name.clone(), written, size, error.text().to_string());
                lines.push(Line {
                    text: format!("{name}: {}", error.text()),
                    failed: true,
                    said: false,
                });
            }
        }
    } else if let Some(upload) = with(|s| s.sending.front().cloned()) {
        let file = with(|s| s.files.get(&upload).cloned());
        let name = file
            .as_ref()
            .map(|file| file.name.clone())
            .unwrap_or_default();
        match send_piece(&upload).await {
            Ok(false) => {}
            Ok(true) => {
                with(|s| s.sending.retain(|id| *id != upload));
                let size = file.as_ref().map_or(0, |file| file.size);
                let as_stored = match crate::upload_row(&upload).await {
                    Ok(row) if row.upload.encoding == "br" => {
                        format!(", compressed to {}", human(row.upload.stored_size))
                    }
                    _ => String::new(),
                };
                lines.push(Line {
                    text: format!("stored {name}  {}{as_stored}", human(size)),
                    failed: false,
                    said: false,
                });
                match file.and_then(|file| file.tree) {
                    // A file of a chosen folder: the folder, if this was its last.
                    Some((dest, _)) => match place_tree(&dest).await {
                        Ok(Some(count)) => lines.push(Line {
                            text: format!(
                                "{} is in place: {count} {}",
                                shown(&user, &dest),
                                if count == 1 { "file" } else { "files" }
                            ),
                            failed: false,
                            said: true,
                        }),
                        Ok(None) => {}
                        Err(error) => lines.push(Line {
                            text: format!(
                                "{} could not be put in place: {}",
                                shown(&user, &dest),
                                error.text()
                            ),
                            failed: true,
                            said: true,
                        }),
                    },
                    // A file chosen itself is in its folder, and is not the plugin's to remember.
                    None => {
                        with(|s| s.files.remove(&upload));
                    }
                }
            }
            Err(error) => {
                with(|s| s.sending.retain(|id| *id != upload));
                record(&upload, &error).await;
                lines.push(Line {
                    text: format!("{name}: {}", error.text()),
                    failed: true,
                    said: false,
                });
            }
        }
    }
    let more = with(|s| !s.hashing.is_empty() || !s.sending.is_empty() || !s.keeping.is_empty());
    (lines, more)
}

/// A piece of work, unless one is being done (then: nothing, and no more).
async fn work() -> (Vec<Line>, bool) {
    if with(|s| std::mem::replace(&mut s.working, true)) {
        return (Vec::new(), false);
    }
    let done = work_piece().await;
    with(|s| s.working = false);
    for line in done.0.iter().filter(|line| line.said) {
        emit().said(line.text.clone(), line.failed);
    }
    done
}

async fn estimate(uploads: &[String]) -> Result<Estimate> {
    let rows = node::rows();
    let (mut bytes, mut held, mut total, mut present) = (0, 0, 0, 0);
    for id in uploads {
        let row = crate::upload_row(id).await?;
        let Some(chunks) = Table::<UploadChunks>::new().get(id).await? else {
            return Err(Error::new(
                "that file is not hashed yet (or is already stored)",
            ));
        };
        let new = crate::new_bytes(&row, &chunks, &rows).await?;
        bytes += new.kept;
        held += new.held;
        total += row.upload.stored_size;
        // What of the file the store has where this upload would keep it.
        let list = chunks.list();
        for group in list.chunks(node::MAX_HAVE) {
            let have = node::have(
                &group
                    .iter()
                    .map(|(hash, _)| Cid::raw(*hash))
                    .collect::<Vec<_>>(),
                row.upload.tier,
            )
            .await?;
            present += group
                .iter()
                .zip(have)
                .filter(|(_, have)| *have)
                .map(|((_, size), _)| *size as u64)
                .sum::<u64>();
        }
    }
    let price = node::upload_price(bytes, held).await?;
    Ok(Estimate {
        total,
        present,
        cost: Cost {
            bytes,
            billed: price.billed,
            amount: price.cost,
            complete: true,
        },
    })
}

fn queue_sends(uploads: &[String]) {
    with(|s| {
        for id in uploads {
            if !s.sending.contains(id) {
                s.sending.push_back(id.clone());
            }
        }
    });
}

/// The name it is kept under, its STORED size, and whether it is stored
/// compressed (what is kept is the file itself, decompressed).
async fn keep(account: &str, path: &str) -> Result<Option<(String, u64, bool)>> {
    let account = account_of(account)?;
    let path = clean(path)?;
    let Some(download) = Files.download_open(account, path.clone()).await? else {
        return Ok(None);
    };
    let suggested = path.rsplit('/').next().unwrap_or("file").to_string();
    let kept = match host::save_file(suggested).await {
        Ok(Some(kept)) => kept,
        other => {
            let _ = Files.download_close(download.id).await;
            return other.map(|_| None).map_err(no_files);
        }
    };
    let size = download.size;
    let compressed = download.encoding == "br";
    emit().download_changed(kept.name.clone(), 0, size, String::new());
    with(|s| {
        s.keeping.push_back(Keeping {
            download,
            handle: kept.handle,
            name: kept.name.clone(),
            next: 0,
            written: 0,
        })
    });
    Ok(Some((kept.name, size, compressed)))
}

/// What a cost is, in a line.
fn cost_line(estimate: &Estimate) -> String {
    let cost = &estimate.cost;
    let price = match (cost.billed, cost.amount.is_empty()) {
        (false, _) => "this network does not charge for storage".to_string(),
        (true, true) => "price not available yet".to_string(),
        (true, false) => format!(
            "estimated cost about {} (the billing token's smallest unit)",
            cost.amount
        ),
    };
    format!(
        "already on the network {}, new storage {}, {price}",
        human(estimate.present),
        human(cost.bytes)
    )
}

async fn begin_upload(to: Option<String>, as_folder: bool) -> Result<Progress> {
    let user = signed_in()?;
    let (account, path) = place(to.as_deref().unwrap_or("/"))?;
    if !is_users(&account) {
        return Err(Error::new(format!(
            "you are signed in as {user}: only your own files can be changed (@me)"
        )));
    }
    if with(|s| s.job.is_some()) {
        return Err(Error::new("another command is running"));
    }
    let chosen = choose(&path, as_folder, tier::REPLICATED).await?;
    if chosen.is_empty() {
        return Err(Error::new("no file was named"));
    }
    let total: u64 = chosen.iter().map(|file| file.size).sum();
    let what = format!(
        "{} {}, {}",
        chosen.len(),
        if chosen.len() == 1 { "file" } else { "files" },
        human(total)
    );
    let line = format!("{what}, to {}: reading", shown(&user, &path));
    with(|s| {
        s.job = Some(Job::Upload {
            uploads: chosen.into_iter().map(|file| file.upload).collect(),
            phase: 0,
            what,
        })
    });
    Ok(Progress::more(vec![line]))
}

/// The first failure among lines, as the command's failure.
fn failure(lines: &[Line]) -> Option<Error> {
    lines
        .iter()
        .find(|line| line.failed)
        .map(|line| Error::new(line.text.clone()))
}

pub struct Local;

impl LocalHandler for Local {
    async fn choose(&self, to: String, as_folder: bool, tier: u8) -> Result<Vec<Chosen>> {
        own_view()?;
        choose(&to, as_folder, tier).await
    }

    async fn set_tier(&self, uploads: Vec<String>, tier: u8) -> Result<()> {
        own_view()?;
        if tier != core::OBJECTIVE && tier != core::REPLICATED {
            return Err(Error::new("a file is kept objective (0) or replicated (1)"));
        }
        for id in uploads {
            let mut row = crate::upload_row(&id).await?;
            if row.upload.state != state::HASHING && row.upload.state != state::READY {
                return Err(Error::new("that file is being sent already"));
            }
            row.upload.tier = tier;
            crate::save(&row).await?;
        }
        Ok(())
    }

    async fn estimate_chosen(&self, uploads: Vec<String>) -> Result<Estimate> {
        own_view()?;
        estimate(&uploads).await
    }

    async fn send_chosen(&self, uploads: Vec<String>) -> Result<()> {
        own_view()?;
        signed_in()?;
        for id in &uploads {
            file_of(id)?;
        }
        queue_sends(&uploads);
        Ok(())
    }

    async fn keep(&self, account: String, path: String) -> Result<Option<String>> {
        own_view()?;
        Ok(keep(&account, &path).await?.map(|(name, _, _)| name))
    }

    async fn work(&self) -> Result<bool> {
        own_view()?;
        Ok(work().await.1)
    }

    async fn cmd_ls(&self, path: String) -> Result<Progress> {
        own_view()?;
        let (account, path) = place(&path)?;
        let Some(mut entries) = names_in(&account, &path).await? else {
            return Err(Error::new(if path == "/" {
                format!("{account} has no files")
            } else {
                format!("{account} has nothing named {path}")
            }));
        };
        entries.sort_by(|a, b| {
            (b.kind == "folder")
                .cmp(&(a.kind == "folder"))
                .then_with(|| a.name.cmp(&b.name))
        });
        let width = entries
            .iter()
            .map(|entry| entry.name.chars().count() + 1)
            .max()
            .unwrap_or(0)
            .max(4);
        let mut lines = vec![format!(
            "{}   {} {}",
            shown(&account, &path),
            entries.len(),
            if entries.len() == 1 {
                "entry"
            } else {
                "entries"
            }
        )];
        for entry in entries {
            let folder = entry.kind == "folder";
            let name = if folder {
                format!("{}/", entry.name)
            } else {
                entry.name.clone()
            };
            let site = if folder && path == "/" && entry.name == "site" {
                format!("   the files of {account}'s website")
            } else {
                String::new()
            };
            // (Of a file stored compressed the store knows the stored size, and says which it is.)
            let stored = if entry.encoding == "br" {
                "  stored compressed"
            } else {
                ""
            };
            lines.push(format!(
                "{name:<width$}  {:>10}  {}{stored}{site}",
                human(entry.size),
                if folder {
                    "folder"
                } else {
                    entry.content_type.as_str()
                }
            ));
        }
        Ok(Progress::done(lines))
    }

    async fn cmd_upload(&self, to: Option<String>) -> Result<Progress> {
        own_view()?;
        begin_upload(to, false).await
    }

    async fn cmd_publish(&self, to: Option<String>) -> Result<Progress> {
        own_view()?;
        if to.is_none() {
            return Err(Error::new("publish needs --to: the folder of your files the named folder becomes (--to @me/site)"));
        }
        begin_upload(to, true).await
    }

    async fn cmd_download(&self, path: String) -> Result<Progress> {
        own_view()?;
        let (account, path) = place(&path)?;
        if with(|s| s.job.is_some()) {
            return Err(Error::new("another command is running"));
        }
        let Some((name, size, compressed)) = keep(&account, &path).await? else {
            return Err(Error::new(format!(
                "{account} has no file {path} (or nowhere to keep it was said)"
            )));
        };
        with(|s| s.job = Some(Job::Download));
        let stored = if compressed { " stored compressed" } else { "" };
        Ok(Progress::more(vec![format!(
            "{}  {}{stored}: keeping it as {name}",
            shown(&account, &path),
            human(size)
        )]))
    }

    async fn cmd_help(&self) -> Result<Progress> {
        own_view()?;
        let lines = [
            "psicl ipfs                                       your files, full screen",
            "psicl ipfs ls @account/folder                    what is in a folder (@me: yours)",
            "psicl ipfs upload <file or folder>… [--to @me/folder]",
            "                                                 adds them to a folder of your files; a folder goes in whole",
            "psicl ipfs publish <folder> --to @me/site        the folder becomes that folder, in one switch (site: the files of your website)",
            "                                                 your website is shown at your address once site is published:",
            "                                                 psibase files upload --to site, or psibase files deploy",
            "psicl ipfs download @account/path [-o <file>]    keeps a file on this computer",
            "",
            "Files and folders of this computer are named as words: your shell completes them (Tab) and expands",
            "them (*.png, ~/photos), and each one named is taken as chosen by you. The app reads those and no others.",
        ];
        Ok(Progress::done(
            lines.iter().map(|line| line.to_string()).collect(),
        ))
    }

    async fn cmd_next(&self) -> Result<Progress> {
        own_view()?;
        let Some(job) = with(|s| s.job.take()) else {
            return Err(Error::new("no command is running"));
        };
        let (lines, more) = work().await;
        if let Some(error) = failure(&lines) {
            return Err(error);
        }
        let mut out: Vec<String> = lines.into_iter().map(|line| line.text).collect();
        match job {
            Job::Upload {
                uploads,
                phase: 0,
                what,
            } => {
                if with(|s| s.hashing.is_empty()) {
                    // Read once: what it costs is said before a byte is sent.
                    for id in &uploads {
                        let row = crate::upload_row(id).await?;
                        if !row.upload.error.is_empty() {
                            return Err(Error::new(row.upload.error));
                        }
                    }
                    out.push(format!("{what}: {}", cost_line(&estimate(&uploads).await?)));
                    queue_sends(&uploads);
                    with(|s| {
                        s.job = Some(Job::Upload {
                            uploads,
                            phase: 1,
                            what,
                        })
                    });
                } else {
                    with(|s| {
                        s.job = Some(Job::Upload {
                            uploads,
                            phase: 0,
                            what,
                        })
                    });
                }
                Ok(Progress::more(out))
            }
            Job::Upload {
                uploads,
                phase,
                what,
            } => {
                if more {
                    with(|s| {
                        s.job = Some(Job::Upload {
                            uploads,
                            phase,
                            what,
                        })
                    });
                    return Ok(Progress::more(out));
                }
                out.push(format!("done: {what}"));
                Ok(Progress::done(out))
            }
            Job::Download => {
                if more {
                    with(|s| s.job = Some(Job::Download));
                    return Ok(Progress::more(out));
                }
                Ok(Progress::done(out))
            }
        }
    }
}
