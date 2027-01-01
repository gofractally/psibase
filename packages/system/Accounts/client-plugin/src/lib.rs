//! accounts' client plugin: `accounts`'s `/client/client-plugin.wasm`.
//!
//! The front of `setcode`: it builds `setcode::setCode` and
//! `setcode::setEntry`, and it owns the person's decisions about which app
//! may have an account's program replaced (the persistent tables `Asked`
//! and `Trusted`) and which may publish an account's pages (`AskedEntry`
//! and `TrustedEntry`: rows of their own, so that neither trust is the
//! other), kept by the host for this device and this person. The whole
//! contract is at the top of `accounts_client_api`.
//!
//! WHAT THE VIEW SHOWS OF THOSE DECISIONS IS A LIVE QUERY (`live`,
//! `accounts_client_api::live`), answered from what the plugin HOLDS of its
//! rows ([`Held`]): they are read once, and from then on every row this
//! plugin writes or erases is folded into what is held as the host confirms
//! it ([`wrote`]), and every open query is answered again. Nothing is read
//! again because something changed, and no view is sent an event to read by.

pub use accounts_client_api as api;

pub mod chain;
pub mod query;

use api::{ApiHandler, Asking, AskingPages, Chosen, TrustedApp, TrustedPages};
use psibase::services::setcode::action_structs::{setCode, setEntry};
/// The kind of the entry that names the folder of an account's pages: the
/// one kind this plugin asks about. The chain's own constant.
pub use psibase::SITE_KIND;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Error, MethodNumber, Page, Result,
    Signal, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use query::Decisions;
use std::cell::{Cell, RefCell};

/// What became of a request.
pub mod decision {
    pub const WAITING: &str = "waiting";
    pub const ALLOWED: &str = "allowed";
    pub const DECLINED: &str = "declined";
}

/// A request of another app's plugin, and what the person said to it. Kept
/// by the host, so that it is still there when the person decides.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub id: String,
    pub app: String,
    pub account: String,
    /// The SHA-256 of the code as it was handed over (the chain's id of
    /// it), in hex: an approval is of these bytes.
    pub code_hash: String,
    /// What the code was stated to inflate to, in bytes: the chain holds
    /// the code to it. An approval is of this size too.
    pub size: u32,
    /// One of [`decision`].
    pub status: String,
    /// Seconds.
    pub asked_at: u64,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// "Always trust `app` to replace the program of `account`."
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Trusted {
    /// `<account>/<app>`: neither name has a `/`.
    pub key: String,
    pub account: String,
    pub app: String,
    /// Seconds.
    pub since: u64,
}
table!(Trusted, persistent, String, |row| row.key.clone());

fn trusted_key(account: &str, app: &str) -> String {
    format!("{account}/{app}")
}

/// A request of another app's plugin to set an entry of an account (its
/// pages), and what the person said to it. A table of its own: a request
/// about a program is no row of it, and the other way round.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AskedEntry {
    pub id: String,
    pub app: String,
    pub account: String,
    /// The entry's kind ([`SITE_KIND`]: the account's pages).
    pub kind: u8,
    /// The entry's hash as it was handed over, in hex: an approval is of
    /// this hash. All zeros: the entry is removed (the pages are taken
    /// down).
    pub hash: String,
    /// One of [`decision`].
    pub status: String,
    /// Seconds.
    pub asked_at: u64,
}
table!(AskedEntry, persistent, String, |row| row.id.clone());

/// "Always trust `app` to publish the pages of `account`" (entries of
/// `kind`). A table of its own: it is no trust to replace the program, and
/// a row of `Trusted` is no trust to publish.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct TrustedEntry {
    /// `<account>/<app>/<kind>`: neither name has a `/`.
    pub key: String,
    pub account: String,
    pub app: String,
    pub kind: u8,
    /// Seconds.
    pub since: u64,
}
table!(TrustedEntry, persistent, String, |row| row.key.clone());

fn trusted_entry_key(account: &str, app: &str, kind: u8) -> String {
    format!("{account}/{app}/{kind}")
}

/// THE ID OF THE FOLDER WHOSE HASH IS `hash`, AS THE FILES APP SHOWS A
/// FOLDER'S ID: the content id of the folder's one directory node, whose
/// SHA-256 the entry's hash is (`psibase::files_format`, the Files app's
/// own rule: `folder_id`). The one place that makes this text: what a view
/// shows under "Folder id" is what this says.
pub fn folder_id(hash: &[u8; 32]) -> String {
    psibase::files_format::Cid::node(*hash).to_string()
}

/// Whether an entry's hash (in hex, as a row holds it) removes the entry.
fn removes(hash: &str) -> bool {
    hash.bytes().all(|digit| digit == b'0')
}

/// Every item of a section, read.
fn items<'a, T: wasmparser::FromReader<'a>>(
    section: wasmparser::SectionLimited<'a, T>,
) -> wasmparser::Result<()> {
    for item in section {
        item?;
    }
    Ok(())
}

/// One part of a module, read through; `Ok(false)`: it is not a core module's.
fn parsed(payload: wasmparser::Payload) -> wasmparser::Result<bool> {
    use wasmparser::Payload::*;
    match payload {
        Version { encoding, .. } => return Ok(encoding == wasmparser::Encoding::Module),
        TypeSection(section) => items(section)?,
        ImportSection(section) => items(section)?,
        FunctionSection(section) => items(section)?,
        TableSection(section) => items(section)?,
        MemorySection(section) => items(section)?,
        TagSection(section) => items(section)?,
        GlobalSection(section) => items(section)?,
        ExportSection(section) => items(section)?,
        ElementSection(section) => items(section)?,
        DataSection(section) => items(section)?,
        CodeSectionEntry(body) => {
            for local in body.get_locals_reader()? {
                local?;
            }
            for operator in body.get_operators_reader()? {
                operator?;
            }
        }
        // A section no core module has.
        UnknownSection { .. } => return Ok(false),
        _ => {}
    }
    Ok(true)
}

/// Why the module `code` (a file a person chose: plain, not compressed) is
/// not a program to send, in words for a person; `Ok`: it is a core
/// WebAssembly module within the size that PARSES, every section and every
/// function's body (wasmparser). It is read, not validated: whether its
/// types hold, and what the chain admits, the chain decides itself.
pub fn check_code(code: &[u8]) -> std::result::Result<(), String> {
    if code.is_empty() {
        return Err("There is no program to send: the file is empty.".to_string());
    }
    if code.len() > api::MAX_CODE {
        return Err(format!(
            "The program is too large: it is {} bytes, and a program is at most {} bytes.",
            code.len(),
            api::MAX_CODE
        ));
    }
    for payload in wasmparser::Parser::new(0).parse_all(code) {
        match payload.and_then(parsed) {
            Err(error) => {
                return Err(format!(
                    "This file is not a WebAssembly program ({}).",
                    error.message()
                ))
            }
            Ok(false) => {
                return Err("This file is not the program of a service: it is a WebAssembly component or has a part no core module has.".to_string());
            }
            Ok(true) => {}
        }
    }
    Ok(())
}

/// The plugin's rows, as it holds them in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    asked: Vec<Asked>,
    trusted: Vec<Trusted>,
    asked_entry: Vec<AskedEntry>,
    trusted_entry: Vec<TrustedEntry>,
}

thread_local! {
    /// WHAT THE PLUGIN HOLDS OF ITS OWN ROWS; none: not read yet (or the
    /// person changed). Read once ([`held`]), then kept by [`wrote`].
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// How many rows this plugin wrote: a read that a write overtook is
    /// not kept.
    static WRITES: Cell<u64> = const { Cell::new(0) };
    /// What is held changed: each open query is evaluated again.
    static CHANGED: Signal = Signal::new();
}

/// Every open live query is evaluated again (and answered again if what it
/// selects is not what it said last).
fn announce() {
    CHANGED.with(Signal::notify_all);
}

/// THE HOST CONFIRMED A WRITE of this plugin's rows: `fold` makes the same
/// change in what is held, and every open query is answered again. Called
/// after the host's answer and never before it: what is held is what the
/// rows are, not what was asked for.
fn wrote(fold: impl FnOnce(&mut Held)) {
    WRITES.with(|w| w.set(w.get() + 1));
    HELD.with(|h| {
        if let Some(held) = h.borrow_mut().as_mut() {
            fold(held)
        }
    });
    announce();
}

/// EVERY ROW OF ONE OF THE PLUGIN'S TABLES, page after page. Where a page
/// ends is the host's to say: at the rows asked for, or sooner (a page has
/// a most of bytes too). So the end of the table is the page's own word
/// (`has_next_page`) and never how many rows a page has; the next page is
/// asked from where this one ended.
async fn every<R: table::Row + Clone>() -> Result<Vec<R>> {
    let table = Table::<R>::new();
    let mut rows = Vec::new();
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let read = table.range(page).await?;
        rows.extend(read.nodes().cloned());
        if !read.page_info.has_next_page {
            return Ok(rows);
        }
        page = Page::after(pcp::page::MAX_PAGE, read.page_info.end_cursor);
    }
}

/// The rows, from memory; read from the host's tables the first time.
async fn held() -> Result<Held> {
    loop {
        if let Some(held) = HELD.with(|h| h.borrow().clone()) {
            return Ok(held);
        }
        let at = WRITES.with(Cell::get);
        let read = Held {
            asked: every::<Asked>().await?,
            trusted: every::<Trusted>().await?,
            asked_entry: every::<AskedEntry>().await?,
            trusted_entry: every::<TrustedEntry>().await?,
        };
        // (A row written while this was read is in it or not: read again.)
        if WRITES.with(Cell::get) == at {
            HELD.with(|h| *h.borrow_mut() = Some(read));
        }
    }
}

async fn put_asked(row: &Asked) -> Result<()> {
    Table::<Asked>::new().put(row).await?;
    wrote(|held| {
        held.asked.retain(|r| r.id != row.id);
        held.asked.push(row.clone());
    });
    Ok(())
}

/// Written only if the row is still `expected`; whether it was.
async fn put_asked_if(row: &Asked, expected: &Asked) -> Result<bool> {
    let written = Table::<Asked>::new().put_if(row, Some(expected)).await?;
    if written {
        wrote(|held| {
            held.asked.retain(|r| r.id != row.id);
            held.asked.push(row.clone());
        });
    }
    Ok(written)
}

async fn erase_asked(id: &String) -> Result<()> {
    Table::<Asked>::new().erase(id).await?;
    wrote(|held| held.asked.retain(|r| &r.id != id));
    Ok(())
}

/// Erased only if the row is still `expected`; whether it was.
async fn erase_asked_if(expected: &Asked) -> Result<bool> {
    let erased = Table::<Asked>::new()
        .erase_if(&expected.id, expected)
        .await?;
    if erased {
        wrote(|held| held.asked.retain(|r| r.id != expected.id));
    }
    Ok(erased)
}

async fn put_trusted(row: &Trusted) -> Result<()> {
    Table::<Trusted>::new().put(row).await?;
    wrote(|held| {
        held.trusted.retain(|r| r.key != row.key);
        held.trusted.push(row.clone());
    });
    Ok(())
}

async fn erase_trusted(key: &String) -> Result<()> {
    Table::<Trusted>::new().erase(key).await?;
    wrote(|held| held.trusted.retain(|r| &r.key != key));
    Ok(())
}

async fn put_asked_entry(row: &AskedEntry) -> Result<()> {
    Table::<AskedEntry>::new().put(row).await?;
    wrote(|held| {
        held.asked_entry.retain(|r| r.id != row.id);
        held.asked_entry.push(row.clone());
    });
    Ok(())
}

/// Written only if the row is still `expected`; whether it was.
async fn put_asked_entry_if(row: &AskedEntry, expected: &AskedEntry) -> Result<bool> {
    let written = Table::<AskedEntry>::new()
        .put_if(row, Some(expected))
        .await?;
    if written {
        wrote(|held| {
            held.asked_entry.retain(|r| r.id != row.id);
            held.asked_entry.push(row.clone());
        });
    }
    Ok(written)
}

async fn erase_asked_entry(id: &String) -> Result<()> {
    Table::<AskedEntry>::new().erase(id).await?;
    wrote(|held| held.asked_entry.retain(|r| &r.id != id));
    Ok(())
}

/// Erased only if the row is still `expected`; whether it was.
async fn erase_asked_entry_if(expected: &AskedEntry) -> Result<bool> {
    let erased = Table::<AskedEntry>::new()
        .erase_if(&expected.id, expected)
        .await?;
    if erased {
        wrote(|held| held.asked_entry.retain(|r| r.id != expected.id));
    }
    Ok(erased)
}

async fn put_trusted_entry(row: &TrustedEntry) -> Result<()> {
    Table::<TrustedEntry>::new().put(row).await?;
    wrote(|held| {
        held.trusted_entry.retain(|r| r.key != row.key);
        held.trusted_entry.push(row.clone());
    });
    Ok(())
}

async fn erase_trusted_entry(key: &String) -> Result<()> {
    Table::<TrustedEntry>::new().erase(key).await?;
    wrote(|held| held.trusted_entry.retain(|r| &r.key != key));
    Ok(())
}

/// What a live query selects from, out of what is held: the requests that
/// wait and are not past (oldest first), and the apps that are trusted;
/// each for a program, and for an account's pages.
fn decisions(held: &Held) -> Decisions {
    let mut asked: Vec<Asked> = held
        .asked
        .iter()
        .filter(|row| waits(row))
        .cloned()
        .collect();
    asked.sort_by(|a, b| (a.asked_at, &a.id).cmp(&(b.asked_at, &b.id)));
    let mut trusted = held.trusted.clone();
    trusted.sort_by(|a, b| a.key.cmp(&b.key));
    // (The pages' kind is the one kind there is a question for: a row of
    // another kind is no request about pages.)
    let mut asked_pages: Vec<AskedEntry> = held
        .asked_entry
        .iter()
        .filter(|row| row.kind == SITE_KIND && waits_entry(row))
        .cloned()
        .collect();
    asked_pages.sort_by(|a, b| (a.asked_at, &a.id).cmp(&(b.asked_at, &b.id)));
    let mut trusted_pages: Vec<TrustedEntry> = held
        .trusted_entry
        .iter()
        .filter(|row| row.kind == SITE_KIND)
        .cloned()
        .collect();
    trusted_pages.sort_by(|a, b| a.key.cmp(&b.key));
    Decisions {
        asked: asked.into_iter().map(asking).collect(),
        trusted: trusted
            .into_iter()
            .map(|row| TrustedApp {
                account: row.account,
                app: row.app,
                since: row.since,
            })
            .collect(),
        asked_pages: asked_pages.into_iter().map(asking_pages).collect(),
        trusted_pages: trusted_pages
            .into_iter()
            .map(|row| TrustedPages {
                account: row.account,
                app: row.app,
                kind: row.kind,
                since: row.since,
            })
            .collect(),
    }
}

/// THE ACCOUNTS A RUN OF AN OPEN QUERY NOTED ARE READ, in one request of the
/// accounts service for all of them (one for each
/// [`api::live::MAX_AUTH_SERVICES`] where a query names more in several
/// selections), and what it said is kept as that query's own. A read that
/// failed, or that answered for another number of accounts than were
/// asked about, is kept as the failure it is: nothing of it says "no
/// account has the name".
async fn read_chain(read: &RefCell<query::Chain>, wanted: &[String]) {
    for asked in wanted.chunks(api::live::MAX_AUTH_SERVICES) {
        let said = chain::auth_services(asked).await;
        let mut kept = read.borrow_mut();
        match said {
            Ok(said) if said.auth_services.len() == asked.len() => {
                // (Of several reads the answer is as of the oldest.)
                kept.block = match kept.auth_services.is_empty() {
                    true => said.block,
                    false => kept.block.min(said.block),
                };
                for (name, auth_service) in asked.iter().zip(said.auth_services) {
                    kept.auth_services.insert(name.clone(), auth_service);
                }
            }
            Ok(said) => {
                kept.unread = Some(format!(
                    "the accounts service answered about {} accounts where {} were asked about",
                    said.auth_services.len(),
                    asked.len()
                ));
                return;
            }
            Err(why) => {
                kept.unread = Some(why.message().to_string());
                return;
            }
        }
    }
}

// The most numbers a query's field takes is no more than the host names in
// one call: "one call of the host for a selection" leans on it, and nothing
// else ties the interface's bound to the library's.
const _: () = assert!(api::live::MAX_ACCOUNT_NAMES <= pcp::names::MAX_ACCOUNT_NAMES);

/// THE NUMBERS A RUN OF AN OPEN QUERY NOTED ARE ASKED OF THE HOST what
/// their accounts are called (`host::account_names`: the one way from a
/// number to a name), in one call for all of them (one for each
/// [`api::live::MAX_ACCOUNT_NAMES`] where a query names more in several
/// selections), and what it said is kept as that query's own.
///
/// THE HOST'S WORD IS BELIEVED ONLY WHERE IT IS A NAME OF THE NUMBER ASKED
/// and not the number's own text: anything else says no name is registered
/// for the number. A call that failed, or that answered another number of
/// names than were asked, is kept as the failure it is: nothing of it says
/// "no name is registered".
async fn ask_names(read: &RefCell<query::Chain>, wanted: &[AccountNumber]) {
    for asked in wanted.chunks(api::live::MAX_ACCOUNT_NAMES) {
        let said = host::account_names(asked.to_vec()).await;
        let mut kept = read.borrow_mut();
        let failed = match said {
            Ok(names) if names.len() == asked.len() => {
                for (number, name) in asked.iter().zip(names) {
                    let called = (AccountNumber::from_text(&name) == Some(*number)
                        && name != number.text())
                    .then_some(name);
                    kept.names.insert(*number, called);
                }
                continue;
            }
            Ok(_) => {
                "the host answered another number of account names than were asked".to_string()
            }
            Err(why) => why.message().to_string(),
        };
        // (The field fails for every number that needs the host: the rest
        // is not asked.)
        kept.unnamed = Some(failed);
        return;
    }
}

/// One answer of a live query: the query run over what is held, after it
/// was read if it was not; and over what this open query read of the chain
/// (`read`), after the accounts a first run noted were read and the
/// numbers it noted were asked of the host.
async fn evaluate(query: &[u8], read: &RefCell<query::Chain>) -> Result<Live> {
    let user = host::user();
    let decisions = match user.is_empty() {
        true => Decisions::default(),
        false => decisions(&held().await?),
    };
    let run = || {
        let root = query::Root::new(user.clone(), decisions.clone(), read.borrow().clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        (root, answer)
    };
    let (mut root, mut answer) = run();
    let wanted = root.wanted.take();
    let wanted_names = root.wanted_names.take();
    if !wanted.is_empty() || !wanted_names.is_empty() {
        // (Each asks nobody where the run noted nothing for it.)
        read_chain(read, &wanted).await;
        ask_names(read, &wanted_names).await;
        // (A query names a fixed set of accounts: this run has every one of
        // them said, or the field fails in the words the read failed with.)
        (root, answer) = run();
    }
    Ok(match root.of_chain.get() {
        // Nothing but the person's decisions, which are this device's rows:
        // of no block, and nothing of them waits for the chain. Every
        // change of the rows is this plugin's own write, said to every open
        // query as the host confirms it ([`wrote`]).
        false => Live {
            block: 0,
            pending: false,
            followed: true,
            answer,
        },
        // Something of the chain: as of the block it was read at when the
        // query was opened. The accounts service says a change of an
        // account's auth service to that account alone, so nothing tells
        // the plugin when to read again: the answer is not followed. (Nor
        // does anything tell it when a number gets a name; the host's word
        // of names comes with no block, so names alone are of block 0.)
        true => Live {
            block: root.chain.block,
            pending: false,
            followed: false,
            answer,
        },
    })
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new("this is for the Accounts app's own view"));
    }
    Ok(())
}

fn now_seconds() -> u64 {
    pcp::now_ms() / 1000
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 16 bytes of the host's randomness (WASI `random_get`, which every host
/// of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

fn asking(row: Asked) -> Asking {
    Asking {
        question: api::question(&row.app, &row.account),
        always: api::always(&row.app),
        id: row.id,
        app: row.app,
        account: row.account,
        code_hash: row.code_hash,
        size: row.size,
        asked_at: row.asked_at,
    }
}

fn past(row: &Asked, now: u64) -> bool {
    now.saturating_sub(row.asked_at) > api::REQUEST_KEPT_S
}

/// The rows of `Asked` that wait and are not past: what the view lists.
fn waits(row: &Asked) -> bool {
    row.status == decision::WAITING && !past(row, now_seconds())
}

/// What the view shows of a request about an account's pages: one of two
/// questions. Taking pages down has no choice that is remembered (its
/// `always` is empty) and no folder.
fn asking_pages(row: AskedEntry) -> AskingPages {
    let (question, note, always, folder) = match removes(&row.hash) {
        true => (
            api::no_pages_question(&row.app, &row.account),
            api::no_pages_note(&row.account),
            String::new(),
            String::new(),
        ),
        false => (
            api::pages_question(&row.app, &row.account),
            api::pages_note(&row.account),
            api::pages_always(&row.app, &row.account),
            psibase::files_format::digest_of_hex(&row.hash)
                .map(|hash| folder_id(&hash))
                .unwrap_or_default(),
        ),
    };
    AskingPages {
        question,
        note,
        always,
        folder_id: folder,
        id: row.id,
        app: row.app,
        account: row.account,
        asked_at: row.asked_at,
    }
}

fn past_entry(row: &AskedEntry, now: u64) -> bool {
    now.saturating_sub(row.asked_at) > api::REQUEST_KEPT_S
}

/// The rows of `AskedEntry` that wait and are not past: what the view lists.
fn waits_entry(row: &AskedEntry) -> bool {
    row.status == decision::WAITING && !past_entry(row, now_seconds())
}

/// `setEntry` of `account` (the entry of `entry_kind` is `hash`), for the
/// transaction that the plugin of `app` has open: added only on the
/// person's word. The twin of [`add_for_app`], over rows of its own.
async fn add_entry_for_app(
    app: &str,
    account: &str,
    entry_kind: u8,
    hash: &[u8; 32],
    method: MethodNumber,
    data: Vec<u8>,
) -> Result<()> {
    // Its transaction, before an approval is used up for it.
    let Some(tx) = host::callers_transaction().await? else {
        return Err(Error::of(
            kind::REFUSED,
            "Another app has an account's pages published in a transaction its own plugin opened.",
        ));
    };
    let hash = hex(hash);
    let removal = removes(&hash);
    let now = now_seconds();
    let rows = every::<AskedEntry>().await?;
    let mut waiting = None;
    // 1. This very request, decided since it was asked.
    for row in rows
        .iter()
        .filter(|row| row.app == app && row.account == account && row.kind == entry_kind)
    {
        // Past, or of another hash (a newer request takes the older one's
        // place: an approval is of the folder that was shown, no other).
        if past_entry(row, now) || row.hash != hash {
            erase_asked_entry(&row.id).await?;
            continue;
        }
        match row.status.as_str() {
            decision::ALLOWED => {
                // Used up BEFORE the action is added, and only by the one
                // call that finds it as it was.
                if erase_asked_entry_if(row).await? {
                    // ACCOUNTS' WORD: the person approved exactly this (this app, this account, this kind, this
                    // hash) in accounts' own view, and that approval is now used up. The host signs on it, unasked.
                    return tx
                        .add_allowed_for(api::SETCODE, method, data, host::Allowed::Once)
                        .await;
                }
            }
            decision::DECLINED => {
                // No, for this request: heard once.
                erase_asked_entry(&row.id).await?;
                return Err(Error::of(
                    kind::DECLINED,
                    match removal {
                        true => api::no_pages_declined(app, account),
                        false => api::pages_declined(app, account),
                    },
                ));
            }
            _ => waiting = Some(row.id.clone()),
        }
    }
    // 2. The person always trusts this app to publish this account's pages.
    //    TAKING PAGES DOWN IS NEVER COVERED: it is asked every time.
    if !removal
        && Table::<TrustedEntry>::new()
            .get(&trusted_entry_key(account, app, entry_kind))
            .await?
            .is_some()
    {
        if let Some(id) = waiting {
            erase_asked_entry(&id).await?;
        }
        // ACCOUNTS' WORD: a standing trust of the person's, for this app, this account and this kind, is on record.
        return tx
            .add_allowed_for(api::SETCODE, method, data, host::Allowed::Standing)
            .await;
    }
    // 3. The person decides, in accounts' own view.
    let id = match waiting {
        Some(id) => id,
        None => {
            let id = hex(&random_bytes()?);
            put_asked_entry(&AskedEntry {
                id: id.clone(),
                app: app.to_string(),
                account: account.to_string(),
                kind: entry_kind,
                hash,
                status: decision::WAITING.to_string(),
                asked_at: now,
            })
            .await?;
            id
        }
    };
    // Shown now, or not: the request is on record either way.
    let _ = host::present("request", id.clone()).await;
    Err(Error::needs_user(
        &host::service(),
        &id,
        format!(
            "Accounts needs your OK: {}",
            match removal {
                true => api::no_pages_question(app, account),
                false => api::pages_question(app, account),
            }
        ),
    ))
}

/// `setCode` of `account` with `code`, for the transaction that the
/// plugin of `app` has open: added only on the person's word.
async fn add_for_app(
    app: &str,
    account: &str,
    code: &[u8],
    inflated_size: u32,
    method: MethodNumber,
    data: Vec<u8>,
) -> Result<()> {
    // Its transaction, before an approval is used up for it.
    let Some(tx) = host::callers_transaction().await? else {
        return Err(Error::of(
            kind::REFUSED,
            "Another app has an account's program replaced in a transaction its own plugin opened.",
        ));
    };
    let code_hash = hex(psibase::sha256(code).as_ref());
    let now = now_seconds();
    let rows = every::<Asked>().await?;
    let mut waiting = None;
    // 1. This very request, decided since it was asked.
    for row in rows
        .iter()
        .filter(|row| row.app == app && row.account == account)
    {
        // Past, or of other bytes or another stated size (a newer request
        // takes the older one's place: an approval is of the program that
        // was shown, no other).
        if past(row, now) || row.code_hash != code_hash || row.size != inflated_size {
            erase_asked(&row.id).await?;
            continue;
        }
        match row.status.as_str() {
            decision::ALLOWED => {
                // Used up BEFORE the action is added, and only by the one
                // call that finds it as it was.
                if erase_asked_if(row).await? {
                    // ACCOUNTS' WORD: the person approved exactly this (this app, this account, these bytes) in
                    // accounts' own view, and that approval is now used up. The host signs on it, unasked.
                    return tx
                        .add_allowed_for(api::SETCODE, method, data, host::Allowed::Once)
                        .await;
                }
            }
            decision::DECLINED => {
                // No, for this request: heard once.
                erase_asked(&row.id).await?;
                return Err(Error::of(
                    kind::DECLINED,
                    format!("You did not allow {app} to replace the program of {account}."),
                ));
            }
            _ => waiting = Some(row.id.clone()),
        }
    }
    // 2. The person always trusts this app for this account.
    if Table::<Trusted>::new()
        .get(&trusted_key(account, app))
        .await?
        .is_some()
    {
        if let Some(id) = waiting {
            erase_asked(&id).await?;
        }
        // ACCOUNTS' WORD: a standing trust of the person's, for this app and this account, is on record.
        // (That row is the whole permission: the decision is this plugin's, read from its own table each
        // time, and no host keeps a record of it.)
        return tx
            .add_allowed_for(api::SETCODE, method, data, host::Allowed::Standing)
            .await;
    }
    // 3. The person decides, in accounts' own view.
    let id = match waiting {
        Some(id) => id,
        None => {
            let id = hex(&random_bytes()?);
            put_asked(&Asked {
                id: id.clone(),
                app: app.to_string(),
                account: account.to_string(),
                code_hash,
                size: inflated_size,
                status: decision::WAITING.to_string(),
                asked_at: now,
            })
            .await?;
            id
        }
    };
    // Shown now, or not (nobody is there; a client where that means leaving
    // the page): the request is on record either way.
    let _ = host::present("request", id.clone()).await;
    Err(Error::needs_user(
        &host::service(),
        &id,
        format!("Accounts needs your OK: {}", api::question(app, account)),
    ))
}

/// The signed-in account, if it is `account`: the chain takes `setCode`
/// from the account itself. Its number, and the NAME it signed in with.
///
/// WHETHER IT IS, IS SAID BY NUMBER. `account` is a caller's text: a name,
/// or the text of a number (a plugin holds accounts as numbers). For an
/// account whose name does not fit its number (a hashed one) the number's
/// text is `#...` and never the name signed in with: the two texts are not
/// compared (`psibase_client_plugin::names`, gofractally/psibase#2718).
/// What is recorded and asked about the account (a request, a trust) is
/// under the name signed in with, whichever text named it.
fn may_replace(account: &str) -> Result<(AccountNumber, String)> {
    signed_in_as(account, "replace its own program")
}

/// The same for an account's pages: the chain takes `setEntry` from the
/// account itself.
fn may_publish(account: &str) -> Result<(AccountNumber, String)> {
    signed_in_as(account, "publish its own pages")
}

/// [`may_replace`]'s rule; `does` is what only the account itself does, for
/// the refusal's words.
fn signed_in_as(account: &str, does: &str) -> Result<(AccountNumber, String)> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let service = AccountNumber::from_exact(account).map_err(|_| {
        Error::of(
            kind::REFUSED,
            format!("{account} is not an account's name."),
        )
    })?;
    if service.value != pcp::rt::user_number().value {
        return Err(Error::of(
            kind::REFUSED,
            format!("You are signed in as {user}. Only {account} can {does}: sign in as {account} first."),
        ));
    }
    Ok((service, user))
}

/// Why code that was handed over to be passed on as given is not sent at
/// all, in words for a person; `Ok`: it is passed on. Nothing of the code is
/// read: this is about its length and the size stated with it.
///
/// `setCode` with no code REMOVES an account's program. This plugin replaces
/// one, and the person is asked about a replacement: no code is never
/// passed on, whoever asks and whatever size is stated with it.
pub fn check_given(inflated_size: u32, code: &[u8]) -> std::result::Result<(), String> {
    if code.is_empty() {
        return Err("There is no program to send: the code is empty.".to_string());
    }
    if inflated_size == 0 {
        return Err(
            "There is no program to send: the code is stated to inflate to no bytes.".to_string(),
        );
    }
    if inflated_size as usize > api::MAX_CODE {
        return Err(format!(
            "The program is too large: it is stated to inflate to {} bytes, and a program is at most {} bytes.",
            inflated_size,
            api::MAX_CODE
        ));
    }
    if code.len() > api::MAX_CODE {
        return Err(format!(
            "The program is too large: its code is {} bytes, and a program is at most {} bytes.",
            code.len(),
            api::MAX_CODE
        ));
    }
    Ok(())
}

/// `setcode::setCode`: its method's number and its packed arguments. `code`
/// is the code as the chain stores it (one Brotli stream) and
/// `inflated_size` what it is stated to inflate to: both go in as given.
fn set_code_action(
    service: AccountNumber,
    inflated_size: u32,
    code: &[u8],
) -> (MethodNumber, Vec<u8>) {
    let data = psio::to_pssz(&setCode {
        service,
        vmType: 0,
        vmVersion: 0,
        inflatedSize: inflated_size,
        code: code.to_vec().into(),
    });
    (
        const { MethodNumber::constant(<setCode as psio::interface::Method>::NAME) },
        data,
    )
}

/// `setcode::setEntry`: its method's number and its packed arguments, the
/// chain's own struct.
fn set_entry_action(
    account: AccountNumber,
    entry_kind: u8,
    hash: [u8; 32],
) -> (MethodNumber, Vec<u8>) {
    let data = psio::to_pssz(&setEntry {
        account,
        kind: entry_kind,
        hash: hash.into(),
    });
    (
        const { MethodNumber::constant(<setEntry as psio::interface::Method>::NAME) },
        data,
    )
}

/// Accounts' own transaction with the one action; its id, as the view
/// reads it: the 32 bytes in hex, and no text where the host was told no id.
async fn send_own(service: AccountNumber, inflated_size: u32, code: Vec<u8>) -> Result<String> {
    let (method, data) = set_code_action(service, inflated_size, &code);
    let mut transaction = host::transaction();
    transaction.add_for(api::SETCODE, method, data);
    let applied = transaction.submit().await?;
    Ok(applied.id.map(|id| hex(&id)).unwrap_or_default())
}

/// The file of `handle` (a plain module), whole, read in the host's pieces;
/// never more than a program may be (one byte more is read, and tells).
async fn read_chosen(handle: u64) -> Result<Vec<u8>> {
    let mut code = Vec::new();
    while code.len() <= api::MAX_CODE {
        let piece = host::read_file(handle, code.len() as u64, host::MAX_READ).await?;
        if piece.is_empty() {
            break;
        }
        code.extend_from_slice(&piece);
    }
    Ok(code)
}

// A creation decision is valid once for this exact parent, service, number
// and network. It does not survive the end of the plugin's session.
#[derive(Clone)]
struct ChildRequest {
    id: String,
    user: String,
    app: String,
    number: u8,
    chain: String,
    expires: u64,
    decision: Option<bool>,
}
thread_local! { static CHILD:RefCell<Option<ChildRequest>>=const {RefCell::new(None)}; }
fn waiting_child(id: &str) -> Result<ChildRequest> {
    own_view_only()?;
    CHILD
        .with(|c| c.borrow().clone())
        .filter(|r| {
            r.id == id
                && r.user == host::user()
                && r.chain == host::chain()
                && r.decision.is_none()
                && r.expires > now_seconds()
        })
        .ok_or_else(|| Error::new("This child request is no longer available"))
}
struct Accounts;

impl ApiHandler for Accounts {
    async fn child_question(&self, id: String) -> Result<String> {
        let req = waiting_child(&id)?;
        Ok(format!("Create {}+{} under the control of @{}? The app can move all funds in this child account. Future versions can do so too. Your primary account keeps its current authorization.",req.user,req.number,req.app))
    }
    async fn answer_child(&self, id: String, allow: bool) -> Result<()> {
        let mut req = waiting_child(&id)?;
        req.decision = Some(allow);
        req.expires = now_seconds() + 15;
        CHILD.with(|cell| *cell.borrow_mut() = Some(req));
        if let Err(e) = host::dismiss(id.clone()).await {
            CHILD.with(|cell| {
                let mut held = cell.borrow_mut();
                if held.as_ref().is_some_and(|r| r.id == id) {
                    held.take();
                }
            });
            return Err(e);
        }
        Ok(())
    }
    async fn request_child(&self, number: u8) -> Result<bool> {
        use psibase::services::accounts::{NewAccountMode, Wrapper};
        let (user, app, chain) = (host::user(), host::sender(), host::chain());
        if number == 0
            || user.is_empty()
            || app.is_empty()
            || app == host::service()
            || app != host::origin()
            || chain.is_empty()
        {
            return Err(Error::of(
                kind::REFUSED,
                "Request a new child from the app itself",
            ));
        }
        let parent = AccountNumber::from_exact(&user).map_err(|_| Error::new("Invalid account"))?;
        let policy = AccountNumber::from_exact(&app).map_err(|_| Error::new("Invalid service"))?;
        if parent.is_subaccount() || parent.value == 0 || policy.value == 0 {
            return Err(Error::new("Sign in as a primary account"));
        }
        let child = parent.with_subaccount(psibase::Subaccount(number));
        let tx = host::join_callers_transaction().await?;
        let answer = CHILD.with(|cell| {
            let mut held = cell.borrow_mut();
            if let Some(req) = held
                .as_ref()
                .filter(|req| req.expires > now_seconds() && req.chain == chain && req.user == user)
            {
                if req.app != app || req.number != number {
                    return Err(Error::new("Another child request is pending"));
                }
                if let Some(choice) = req.decision {
                    held.take();
                    return Ok(Ok(choice));
                }
                return Ok(Err(req.id.clone()));
            }
            let id = format!("child-{}", hex(&random_bytes()?));
            *held = Some(ChildRequest {
                id: id.clone(),
                user: user.clone(),
                app: app.clone(),
                chain: chain.clone(),
                number,
                decision: None,
                expires: now_seconds() + 120,
            });
            Ok(Err(id))
        })?;
        match answer {
            Err(id) => {
                let _ = host::present("request", id.clone()).await;
                return Err(Error::needs_user(
                    &host::service(),
                    &id,
                    "Accounts needs your approval to create a child",
                ));
            }
            Ok(false) => return Ok(false),
            Ok(true) => {}
        }
        if host::user() != user
            || host::chain() != chain
            || host::origin() != app
            || host::sender() != app
        {
            return Err(Error::new("The account, network or app changed"));
        }
        let action =
            Wrapper::pack_from(parent).newAccount(child, policy, NewAccountMode::RequireNew);
        // Only after consuming this one decision in Accounts' own view.
        tx.add_allowed(action.method, action.rawData.to_vec(), host::Allowed::Once)
            .await?;
        Ok(true)
    }

    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another person's rows are other rows: nothing held is theirs.
        CHILD.with(|c| *c.borrow_mut() = None);
        HELD.with(|h| *h.borrow_mut() = None);
        announce();
        Ok(())
    }

    async fn set_code(
        &self,
        account: String,
        inflated_size: u32,
        code: Vec<u8>,
    ) -> Result<Option<String>> {
        let (service, account) = may_replace(&account)?;
        // The code and its stated size are passed on as they were given:
        // nothing here inflates, compresses or reads them. The chain holds
        // the code to the size and to its own rules, or refuses the action.
        // Only what is no program by its length is refused here, and first
        // of all no code at all, which the chain would take as a removal.
        check_given(inflated_size, &code).map_err(|why| Error::of(kind::REFUSED, why))?;

        let (sender, origin) = (host::sender(), host::origin());
        let own = own_view();
        // WHO ASKS, before the program is packed: this app's own view, or
        // another app's plugin on that app's own page, with a transaction open.
        // (The origin is an app's name, by the broker's word: so a sender that is the origin is a plugin, no view.)
        let other = !own && sender != host::service() && origin == sender;
        if !own && !other {
            return Err(Error::of(
                kind::REFUSED,
                "An account's program is replaced from the Accounts app, or by an app's own plugin while you are on that app's page.",
            ));
        }
        if own {
            return Ok(Some(send_own(service, inflated_size, code).await?));
        }
        let (method, data) = set_code_action(service, inflated_size, &code);
        add_for_app(&sender, &account, &code, inflated_size, method, data).await?;
        Ok(None)
    }

    async fn choose_program(&self) -> Result<Option<Chosen>> {
        own_view_only()?;
        let picked = host::pick_files(host::PickOptions {
            title: api::CHOOSE_TITLE.to_string(),
            multiple: false,
            files: true,
            folders: false,
        })
        .await?;
        let Some(file) = picked.into_iter().next() else {
            return Ok(None);
        };
        // A file larger than any program is not read at all.
        let (code_hash, problem) = if file.size > api::MAX_CODE as u64 {
            (
                String::new(),
                format!(
                    "The program is too large: it is {} bytes, and a program is at most {} bytes.",
                    file.size,
                    api::MAX_CODE
                ),
            )
        } else {
            let code = read_chosen(file.handle).await?;
            (
                hex(psibase::sha256(&code).as_ref()),
                check_code(&code).err().unwrap_or_default(),
            )
        };
        Ok(Some(Chosen {
            handle: file.handle,
            name: file.name,
            size: file.size,
            code_hash,
            problem,
        }))
    }

    async fn replace_program(
        &self,
        account: String,
        handle: u64,
        code_hash: String,
    ) -> Result<String> {
        own_view_only()?;
        let (service, _) = may_replace(&account)?;
        let module = read_chosen(handle).await?;
        // What is sent is what the person was shown, or nothing is.
        if hex(psibase::sha256(&module).as_ref()) != code_hash {
            return Err(Error::of(
                kind::REFUSED,
                "The file changed after you chose it. Choose it again.",
            ));
        }
        check_code(&module).map_err(|why| Error::of(kind::REFUSED, why))?;
        // The file is a plain module: it is sent as a stream that holds it
        // not compressed, and its own length is the size stated.
        let size = module.len() as u32;
        send_own(service, size, psibase::code_not_compressed(&module)).await
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        let changed = CHANGED.with(Signal::clone);
        // What THIS open query read of the chain: read when the query first
        // selects it, and kept for as long as the query is open.
        let read = RefCell::new(query::Chain::default());
        pcp::live::serve(&changed, || evaluate(&query, &read)).await
    }

    async fn answer_request(&self, id: String, allow: bool, always: bool) -> Result<()> {
        // The decision is the person's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        own_view_only()?;
        let Some(row) = Table::<Asked>::new().get(&id).await?.filter(waits) else {
            // No request about a program: one about an account's pages
            // (an id is of one table: 16 bytes of randomness).
            if let Some(row) = Table::<AskedEntry>::new()
                .get(&id)
                .await?
                .filter(waits_entry)
            {
                return answer_entry(row, allow, always).await;
            }
            // (It may have run out as time passed, which no clock here
            // says: the open queries are answered again, without it.)
            announce();
            return Err(Error::new("that request is not waiting any more"));
        };
        if allow && always {
            // The row is the trust, all of it: nobody else is told.
            put_trusted(&Trusted {
                key: trusted_key(&row.account, &row.app),
                account: row.account.clone(),
                app: row.app.clone(),
                since: now_seconds(),
            })
            .await?;
            // The call that waits is covered by the trust: no approval is left behind.
            erase_asked(&id).await?;
        } else {
            let status = if allow {
                decision::ALLOWED
            } else {
                decision::DECLINED
            };
            let decided = Asked {
                status: status.to_string(),
                ..row.clone()
            };
            if !put_asked_if(&decided, &row).await? {
                return Err(Error::new("that request is not waiting any more"));
            }
        }
        // Done: the client goes back to where the person was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }

    async fn distrust(&self, account: String, app: String) -> Result<()> {
        own_view_only()?;
        erase_trusted(&trusted_key(&account, &app)).await
    }

    async fn set_entry(
        &self,
        account: String,
        entry_kind: u8,
        hash: Vec<u8>,
    ) -> Result<Option<String>> {
        let (service, account) = may_publish(&account)?;
        // WHAT: an account's pages, and no other kind of entry: there is
        // no question for another.
        if entry_kind != SITE_KIND {
            return Err(Error::of(
                kind::REFUSED,
                format!("Only an account's pages are published this way: an entry of kind {entry_kind} is not."),
            ));
        }
        // A hash is 32 bytes, as they were handed over: none is cut or
        // filled up (a folder's id of 36 bytes is not its hash).
        let hash: [u8; api::ENTRY_HASH_BYTES] = hash.try_into().map_err(|given: Vec<u8>| {
            Error::of(
                kind::REFUSED,
                format!(
                    "A folder's hash is {} bytes: {} were given.",
                    api::ENTRY_HASH_BYTES,
                    given.len()
                ),
            )
        })?;

        // WHO ASKS: another app's plugin on that app's own page, with a
        // transaction open. Accounts' own view holds no pages to publish.
        let (sender, origin) = (host::sender(), host::origin());
        if own_view() {
            return Err(Error::of(
                kind::REFUSED,
                "Pages are published from the app that holds them.",
            ));
        }
        // (The origin is an app's name, by the broker's word: so a sender that is the origin is a plugin, no view.)
        if sender == host::service() || origin != sender {
            return Err(Error::of(
                kind::REFUSED,
                "An account's pages are published by an app's own plugin while you are on that app's page.",
            ));
        }
        let (method, data) = set_entry_action(service, entry_kind, hash);
        add_entry_for_app(&sender, &account, entry_kind, &hash, method, data).await?;
        Ok(None)
    }

    async fn distrust_entry(&self, account: String, app: String, entry_kind: u8) -> Result<()> {
        own_view_only()?;
        erase_trusted_entry(&trusted_entry_key(&account, &app, entry_kind)).await
    }
}

/// The person's decision about a request about an account's pages
/// (`answer_request`, for a row of `AskedEntry` that waits).
async fn answer_entry(row: AskedEntry, allow: bool, always: bool) -> Result<()> {
    if allow && always {
        // TAKING PAGES DOWN IS ASKED EVERY TIME: nobody was offered the
        // choice to remember it, so a decision that says so is no decision
        // of the person's. The request still waits.
        if removes(&row.hash) {
            return Err(Error::of(
                kind::REFUSED,
                "Taking an account's pages down is asked every time: no app is always trusted with it.",
            ));
        }
        // The row is the trust, all of it: nobody else is told.
        put_trusted_entry(&TrustedEntry {
            key: trusted_entry_key(&row.account, &row.app, row.kind),
            account: row.account.clone(),
            app: row.app.clone(),
            kind: row.kind,
            since: now_seconds(),
        })
        .await?;
        // The call that waits is covered by the trust: no approval is left behind.
        erase_asked_entry(&row.id).await?;
    } else {
        let status = if allow {
            decision::ALLOWED
        } else {
            decision::DECLINED
        };
        let decided = AskedEntry {
            status: status.to_string(),
            ..row.clone()
        };
        if !put_asked_entry_if(&decided, &row).await? {
            return Err(Error::new("that request is not waiting any more"));
        }
    }
    // Done: the client goes back to where the person was, and the call
    // that needed this is delivered once more.
    host::dismiss(row.id).await
}

psibase_client_plugin::export! {
    contract: 6,
    interfaces: [api::api::Tag],
    tables: [Asked, Trusted, AskedEntry, TrustedEntry],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Accounts, &m.method, &m.body).await
    },
}
