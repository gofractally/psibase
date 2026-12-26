//! accounts' client plugin: `accounts`'s `/client/client-plugin.wasm`.
//!
//! The front of `setcode`: it builds `setcode::setCode`, and it owns the
//! person's decisions about which app may have an account's program
//! replaced (the persistent tables `Asked` and `Trusted`, kept by the host
//! for this device and this person). The whole contract is at the top of
//! `accounts_client_api`.
//!
//! WHAT THE VIEW SHOWS OF THOSE DECISIONS IS A LIVE QUERY (`live`,
//! `accounts_client_api::live`), answered from what the plugin HOLDS of its
//! rows ([`Held`]): they are read once, and from then on every row this
//! plugin writes or erases is folded into what is held as the host confirms
//! it ([`wrote`]), and every open query is answered again. Nothing is read
//! again because something changed, and no view is sent an event to read by.

pub use accounts_client_api as api;

pub mod query;

use api::{ApiHandler, Asking, Chosen, TrustedApp};
use psibase::services::setcode::action_structs::setCode;
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Error, Page, Result, Signal, Table,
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
/// WebAssembly module, of no more bytes than a chain can take, that PARSES,
/// every section and every function's body (wasmparser). It is read, not
/// validated: whether its types hold, and what this chain admits (its own
/// limit of a module's size is one of those), the chain decides itself.
///
/// How long a file is, is not said in the refusal of one that is too long:
/// it is not read to its end.
pub fn check_code(code: &[u8]) -> std::result::Result<(), String> {
    if code.is_empty() {
        return Err("There is no program to send: the file is empty.".to_string());
    }
    if code.len() > api::MAX_CODE {
        return Err(format!(
            "The file is too large: no network takes a program of more than {} bytes.",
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

/// What a file the person chose goes out as: the size stated for it, which
/// is the module's own length, and the code, the module as ONE BROTLI STREAM
/// (`compress` makes it). `Err`: why the file is no program to send
/// ([`check_code`]), or why its code is not sent ([`check_given`]: the one
/// rule for all code this plugin sends, whoever formed it).
///
/// THE MODULE IS CHECKED AS IT IS, AND ONLY THEN COMPRESSED. Once it is a
/// stream nothing here reads it again (a plugin compresses; it inflates
/// nothing), and a file that is refused is not compressed at all.
///
/// The plugin gives `psibase::compress_code`, the compressor of the tool
/// that installs a package: the same module is then the same code from
/// both, under the same hash. (It is a parameter so that a test sees
/// whether it ran, and what becomes of a stream of any length.)
pub fn chosen_code(
    module: &[u8],
    compress: impl FnOnce(&[u8]) -> Vec<u8>,
) -> std::result::Result<(u32, Vec<u8>), String> {
    check_code(module)?;
    // (Within a module's most, by the check: the length fits the number.)
    let size = module.len() as u32;
    let code = compress(module);
    check_given(size, &code)?;
    Ok((size, code))
}

/// The file the person chose last, as the plugin keeps it from
/// `choose_program` to `replace_program`: THE CODE THAT WAS HASHED FOR THE
/// PERSON IS THE CODE THAT IS SENT. The file is read once and compressed
/// once; nothing is read or compressed again when the person confirms, so
/// what is sent cannot be other bytes than the ones whose hash was shown.
struct Kept {
    /// The host's number for the file.
    handle: u64,
    /// As `Chosen::code_hash`: the SHA-256 of `code`, in hex.
    code_hash: String,
    /// The module's own length: the size stated with the code.
    size: u32,
    /// The module as one Brotli stream.
    code: Vec<u8>,
    /// As `Chosen::problem`. Not empty: there is no code.
    problem: String,
}

thread_local! {
    /// One file at most: choosing again lets go of the earlier one, and so
    /// does another person signing in. Sent: let go of.
    static CHOSEN: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

/// The code to send for (`handle`, `code_hash`), taken out of what is kept;
/// `Err`: why there is none, in words for a person (and what is kept stays).
fn take_chosen(handle: u64, code_hash: &str) -> std::result::Result<Kept, String> {
    CHOSEN.with(|chosen| {
        let mut chosen = chosen.borrow_mut();
        match chosen.as_ref() {
            Some(kept) if kept.handle == handle => {
                if !kept.problem.is_empty() {
                    return Err(kept.problem.clone());
                }
                if kept.code_hash != code_hash {
                    return Err(
                        "That is not the code you were shown. Choose the file again.".to_string(),
                    );
                }
            }
            _ => return Err("That file is not chosen any more. Choose it again.".to_string()),
        }
        Ok(chosen.take().expect("seen above"))
    })
}

/// The plugin's rows, as it holds them in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    asked: Vec<Asked>,
    trusted: Vec<Trusted>,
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

/// The rows, from memory; read from the host's tables the first time.
async fn held() -> Result<Held> {
    loop {
        if let Some(held) = HELD.with(|h| h.borrow().clone()) {
            return Ok(held);
        }
        let at = WRITES.with(Cell::get);
        let all = Page::first(pcp::page::MAX_PAGE);
        let read = Held {
            asked: Table::<Asked>::new()
                .range(all.clone())
                .await?
                .nodes()
                .cloned()
                .collect(),
            trusted: Table::<Trusted>::new()
                .range(all)
                .await?
                .nodes()
                .cloned()
                .collect(),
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

/// What a live query selects from, out of what is held: the requests that
/// wait and are not past (oldest first), and the apps that are trusted.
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
    }
}

/// One answer of a live query: the query run over what is held, after it
/// was read if it was not.
async fn evaluate(query: &[u8]) -> Result<Live> {
    let user = host::user();
    let decisions = match user.is_empty() {
        true => Decisions::default(),
        false => decisions(&held().await?),
    };
    let root = query::Root { user, decisions };
    let answer = psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    Ok(Live {
        // (The person's decisions are this device's rows: of no block, and
        // nothing of them waits for the chain.)
        block: 0,
        pending: false,
        // Every change of the rows is this plugin's own write, said to
        // every open query as the host confirms it ([`wrote`]).
        followed: true,
        answer,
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

/// `setCode` of `account` with `code`, for the transaction `tx` that the
/// plugin of `app` opened: added only on the person's word.
async fn add_for_app(
    app: &str,
    account: &str,
    code: &[u8],
    inflated_size: u32,
    method: String,
    data: Vec<u8>,
    tx: u64,
) -> Result<()> {
    let code_hash = hex(psibase::sha256(code).as_ref());
    let now = now_seconds();
    let table = Table::<Asked>::new();
    let rows = table.range(Page::first(pcp::page::MAX_PAGE)).await?;
    let mut waiting = None;
    // 1. This very request, decided since it was asked.
    for row in rows
        .nodes()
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
                    let added = host::join_transaction(tx)
                        .add_allowed(method, data, host::Allowed::Once)
                        .await;
                    // THE HOST SAID NO: the action is in no transaction and nothing was signed on the
                    // approval, so it was not used. It is given back as it was (its time still runs from
                    // when it was asked). Not where no answer came: the action may be in the transaction.
                    // WHAT BECOMES OF THE TRANSACTION AFTERWARDS IS NOT TOLD HERE: its opener hears it, a
                    // plugin that joined does not. An approval whose action the chain refused stays used.
                    if added
                        .as_ref()
                        .is_err_and(|no| no.kind() != kind::UNKNOWN_OUTCOME)
                    {
                        let _ = put_asked(row).await;
                    }
                    return added;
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
        return host::join_transaction(tx)
            .add_allowed(method, data, host::Allowed::Standing)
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
            format!("You are signed in as {user}. Only {account} can replace its own program: sign in as {account} first."),
        ));
    }
    Ok((service, user))
}

/// The bytes of a code's row beside the code itself
/// (doc/consensus/claims.md, "The code's row": 46 bytes and the stream).
pub const CODE_ROW_FIXED: usize = 46;

/// The most bytes of code (the stream) ANY chain stores. A code's row is a
/// value like any other, and no chain's `maxValueSize` is above 15 MiB.
pub const MAX_STREAM: usize = (15 << 20) - CODE_ROW_FIXED;

/// Why code is not sent at all, in words for a person; `Ok`: it is sent as
/// given. Nothing of the code is read: this is about its length and the
/// size stated with it.
///
/// REFUSED IS ONLY WHAT NO CHAIN TAKES AS A REPLACEMENT (doc/consensus/claims.md,
/// section 5), so that the plugin never refuses what the chain would take:
///
/// - no code: `setCode` with no code REMOVES an account's program. The
///   chain takes that, as a removal. This plugin replaces a program, and the
///   person is asked about a replacement: no code is never passed on,
///   whoever asks and whatever size is stated with it;
/// - a stated size of zero: a module of no bytes, which no chain admits;
/// - a stated size above [`api::MAX_CODE`], the node's limit on every chain;
/// - code longer than [`MAX_STREAM`], which is in no chain's row.
///
/// THIS CHAIN'S OWN LIMITS (`maxModuleBytes`, `maxValueSize`, a
/// transaction's size) may be lower. They are rows of the chain that no
/// plugin can read, and the chain applies them itself: its refusal is the
/// opener's to hear.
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
            "The code is stated to inflate to {} bytes: no network takes a program of more than {} bytes.",
            inflated_size,
            api::MAX_CODE
        ));
    }
    if code.len() > MAX_STREAM {
        return Err(format!(
            "The code is {} bytes: no network stores code of more than {} bytes.",
            code.len(),
            MAX_STREAM
        ));
    }
    Ok(())
}

/// `setcode::setCode`: its method's name and its packed arguments. `code`
/// is the code as the chain stores it (one Brotli stream) and
/// `inflated_size` what it is stated to inflate to: both go in as given.
fn set_code_action(
    service: AccountNumber,
    inflated_size: u32,
    code: &[u8],
) -> (&'static str, Vec<u8>) {
    let data = psio::to_pssz(&setCode {
        service,
        vmType: 0,
        vmVersion: 0,
        inflatedSize: inflated_size,
        code: code.to_vec().into(),
    });
    (<setCode as psio::interface::Method>::NAME, data)
}

/// Accounts' own transaction with the one action; its id.
async fn send_own(service: AccountNumber, inflated_size: u32, code: &[u8]) -> Result<String> {
    let (name, data) = set_code_action(service, inflated_size, code);
    let mut transaction = host::transaction();
    transaction.add_for(api::SETCODE, name, data);
    Ok(transaction.submit().await?.id)
}

/// The file of `handle` (a plain module), read in the host's pieces: whole,
/// or its first [`api::MAX_CODE`] + 1 bytes (one byte more than any module
/// may be is asked for, and tells that the file is longer; the rest of such
/// a file is not read).
async fn read_chosen(handle: u64) -> Result<Vec<u8>> {
    let most = api::MAX_CODE + 1;
    let mut file = Vec::new();
    while file.len() < most {
        let length = (most - file.len()).min(host::MAX_READ as usize) as u32;
        let piece = host::read_file(handle, file.len() as u64, length).await?;
        if piece.is_empty() {
            break;
        }
        file.extend_from_slice(&piece);
    }
    Ok(file)
}

struct Accounts;

impl ApiHandler for Accounts {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another person's rows are other rows: nothing held is theirs,
        // and neither is a file the one before chose.
        HELD.with(|h| *h.borrow_mut() = None);
        CHOSEN.with(|c| *c.borrow_mut() = None);
        announce();
        Ok(())
    }

    async fn set_code(
        &self,
        account: String,
        inflated_size: u32,
        code: Vec<u8>,
        tx: Option<u64>,
    ) -> Result<Option<String>> {
        let (service, account) = may_replace(&account)?;
        // The code and its stated size are passed on as they were given:
        // nothing here inflates, compresses or reads them. The chain holds
        // the code to the size and to its own rules, or refuses the action.
        // Only what no chain takes as a replacement is refused here, and
        // first of all no code at all, which the chain takes as a removal.
        check_given(inflated_size, &code).map_err(|why| Error::of(kind::REFUSED, why))?;

        let (sender, origin) = (host::sender(), host::origin());
        let own = own_view();
        // WHO ASKS, before the program is packed: this app's own view, or
        // another app's plugin on that app's own page, with its transaction.
        // (The origin is an app's name, by the broker's word: so a sender that is the origin is a plugin, no view.)
        let other = !own && sender != host::service() && origin == sender;
        if !own && !other {
            return Err(Error::of(
                kind::REFUSED,
                "An account's program is replaced from the Accounts app, or by an app's own plugin while you are on that app's page.",
            ));
        }
        match (own, tx) {
            (true, None) => Ok(Some(send_own(service, inflated_size, &code).await?)),
            (true, Some(_)) => Err(Error::of(
                kind::REFUSED,
                "The Accounts app sends its own transaction: it joins none.",
            )),
            (false, None) => Err(Error::of(
                kind::REFUSED,
                "Another app has an account's program replaced in a transaction its own plugin opened.",
            )),
            (false, Some(tx)) => {
                let (name, data) = set_code_action(service, inflated_size, &code);
                let method = host::fronted_method(api::SETCODE, name);
                add_for_app(&sender, &account, &code, inflated_size, method, data, tx).await?;
                Ok(None)
            }
        }
    }

    async fn choose_program(&self) -> Result<Option<Chosen>> {
        own_view_only()?;
        // Choosing again lets go of the file chosen before.
        CHOSEN.with(|c| *c.borrow_mut() = None);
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
        // What the file is, is said of the bytes that were read: how long
        // the host says it is decides nothing and is not shown.
        let module = read_chosen(file.handle).await?;
        // Checked as the plain module it is, then compressed, once: one
        // Brotli stream, the size stated with it the file's own length. The
        // hash is of that stream, as the chain's is: what the chain will
        // hold for this code, which is not the hash of the file.
        let kept = match chosen_code(&module, psibase::compress_code) {
            Ok((size, code)) => Kept {
                handle: file.handle,
                code_hash: hex(psibase::sha256(&code).as_ref()),
                size,
                code,
                problem: String::new(),
            },
            Err(problem) => Kept {
                handle: file.handle,
                code_hash: String::new(),
                size: 0,
                code: Vec::new(),
                problem,
            },
        };
        let chosen = Chosen {
            handle: file.handle,
            name: file.name,
            size: module.len() as u64,
            code_hash: kept.code_hash.clone(),
            problem: kept.problem.clone(),
        };
        CHOSEN.with(|c| *c.borrow_mut() = Some(kept));
        Ok(Some(chosen))
    }

    async fn replace_program(
        &self,
        account: String,
        handle: u64,
        code_hash: String,
    ) -> Result<String> {
        own_view_only()?;
        let (service, _) = may_replace(&account)?;
        // What is sent is what the person was shown, or nothing is: the
        // very bytes whose hash was shown, kept since then.
        let kept = take_chosen(handle, &code_hash).map_err(|why| Error::of(kind::REFUSED, why))?;
        let sent = send_own(service, kept.size, &kept.code).await;
        if sent.is_err() {
            // Not sent, or nobody knows: it is still the file that was
            // chosen, unless another was chosen meanwhile.
            CHOSEN.with(|c| {
                c.borrow_mut().get_or_insert(kept);
            });
        }
        sent
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        let changed = CHANGED.with(Signal::clone);
        pcp::live::serve(&changed, || evaluate(&query)).await
    }

    async fn answer_request(&self, id: String, allow: bool, always: bool) -> Result<()> {
        // The decision is the person's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        own_view_only()?;
        let Some(row) = Table::<Asked>::new().get(&id).await?.filter(waits) else {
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
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [Asked, Trusted],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Accounts, &m.method, &m.body).await
    },
}
