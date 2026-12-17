//! accounts' client plugin: `accounts`'s `/client/client-plugin.wasm`.
//!
//! The front of `setcode`: it builds `setcode::setCode`, and it owns the
//! person's decisions about which app may have an account's program
//! replaced (the persistent tables `Asked` and `Trusted`, kept by the host
//! for this device and this person). The whole contract is at the top of
//! `accounts_client_api`.

pub use accounts_client_api as api;

use api::{events, ApiHandler, Asking, Chosen, TrustedApp};
use psibase::services::setcode::action_structs::setCode;
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Connection, Error, Notify, Page, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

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
    /// The SHA-256 of the program, in hex: an approval is of these bytes.
    pub code_hash: String,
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

/// Why `code` is not a program to send, in words for a person; `Ok`: it is
/// a core WebAssembly module within the size that PARSES, every section and
/// every function's body (wasmparser). It is read, not validated: whether
/// its types hold, and what the chain admits, the chain decides itself.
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

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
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
    method: String,
    data: Vec<u8>,
    tx: u64,
) -> Result<()> {
    let code_hash = hex(psibase::sha256(code).as_ref());
    let now = now_seconds();
    let table = Table::<Asked>::new();
    let rows = table.range(Page::first(pcp::page::MAX_PAGE)).await?;
    let mut waiting = None;
    let mut changed = false;
    // 1. This very request, decided since it was asked.
    for row in rows
        .nodes()
        .filter(|row| row.app == app && row.account == account)
    {
        // Past, or of other bytes (a newer request takes the older one's
        // place: an approval is of the program that was shown, no other).
        if past(row, now) || row.code_hash != code_hash {
            table.erase(&row.id).await?;
            changed = true;
            continue;
        }
        match row.status.as_str() {
            decision::ALLOWED => {
                // Used up BEFORE the action is added, and only by the one
                // call that finds it as it was.
                if table.erase_if(&row.id, row).await? {
                    emit().requests_changed();
                    // ACCOUNTS' WORD: the person approved exactly this (this app, this account, these bytes) in
                    // accounts' own view, and that approval is now used up. The host signs on it, unasked.
                    return host::join_transaction(tx)
                        .add_allowed(method, data, host::Allowed::Once)
                        .await;
                }
            }
            decision::DECLINED => {
                // No, for this request: heard once.
                table.erase(&row.id).await?;
                emit().requests_changed();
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
            table.erase(&id).await?;
            changed = true;
        }
        if changed {
            emit().requests_changed();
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
            table
                .put(&Asked {
                    id: id.clone(),
                    app: app.to_string(),
                    account: account.to_string(),
                    code_hash,
                    size: code.len() as u32,
                    status: decision::WAITING.to_string(),
                    asked_at: now,
                })
                .await?;
            changed = true;
            id
        }
    };
    if changed {
        emit().requests_changed();
    }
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
/// from the account itself.
fn may_replace(account: &str) -> Result<AccountNumber> {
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
    if account != user {
        return Err(Error::of(
            kind::REFUSED,
            format!("You are signed in as {user}. Only {account} can replace its own program: sign in as {account} first."),
        ));
    }
    Ok(service)
}

/// `setcode::setCode`: its method's name and its packed arguments.
fn set_code_action(service: AccountNumber, code: &[u8]) -> (&'static str, Vec<u8>) {
    let data = psio::to_pssz(&setCode {
        service,
        vmType: 0,
        vmVersion: 0,
        code: code.to_vec().into(),
    });
    (<setCode as psio::interface::Method>::NAME, data)
}

/// Accounts' own transaction with the one action; its id.
async fn send_own(service: AccountNumber, code: Vec<u8>) -> Result<String> {
    let (name, data) = set_code_action(service, &code);
    let mut transaction = host::transaction();
    transaction.add_for(api::SETCODE, name, data);
    Ok(transaction.submit().await?.id)
}

/// The file of `handle`, whole, read in the host's pieces; never more
/// than a program may be (one byte more is read, and tells).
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

struct Accounts;

impl ApiHandler for Accounts {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn set_code(
        &self,
        account: String,
        code: Vec<u8>,
        tx: Option<u64>,
    ) -> Result<Option<String>> {
        let service = may_replace(&account)?;
        check_code(&code).map_err(|why| Error::of(kind::REFUSED, why))?;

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
            (true, None) => Ok(Some(send_own(service, code).await?)),
            (true, Some(_)) => Err(Error::of(
                kind::REFUSED,
                "The Accounts app sends its own transaction: it joins none.",
            )),
            (false, None) => Err(Error::of(
                kind::REFUSED,
                "Another app has an account's program replaced in a transaction its own plugin opened.",
            )),
            (false, Some(tx)) => {
                let (name, data) = set_code_action(service, &code);
                let method = host::fronted_method(api::SETCODE, name);
                add_for_app(&sender, &account, &code, method, data, tx).await?;
                Ok(None)
            }
        }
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
        let service = may_replace(&account)?;
        let code = read_chosen(handle).await?;
        // What is sent is what the person was shown, or nothing is.
        if hex(psibase::sha256(&code).as_ref()) != code_hash {
            return Err(Error::of(
                kind::REFUSED,
                "The file changed after you chose it. Choose it again.",
            ));
        }
        check_code(&code).map_err(|why| Error::of(kind::REFUSED, why))?;
        send_own(service, code).await
    }

    async fn requests(&self, page: Page) -> Result<Connection<Asking>> {
        own_view_only()?;
        let mut rows = Table::<Asked>::new().range(page).await?;
        rows.edges.retain(|edge| waits(&edge.node));
        Ok(rows.map(asking))
    }

    async fn pending_request(&self, id: String) -> Result<Option<Asking>> {
        own_view_only()?;
        Ok(Table::<Asked>::new()
            .get(&id)
            .await?
            .filter(waits)
            .map(asking))
    }

    async fn answer_request(&self, id: String, allow: bool, always: bool) -> Result<()> {
        // The decision is the person's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        own_view_only()?;
        let table = Table::<Asked>::new();
        let Some(row) = table.get(&id).await?.filter(waits) else {
            return Err(Error::new("that request is not waiting any more"));
        };
        if allow && always {
            let trusted = Table::<Trusted>::new();
            let written = Trusted {
                key: trusted_key(&row.account, &row.app),
                account: row.account.clone(),
                app: row.app.clone(),
                since: now_seconds(),
            };
            // The row is the trust, all of it: nobody else is told.
            trusted.put(&written).await?;
            emit().trust_changed(row.app.clone());
            // The call that waits is covered by the trust: no approval is left behind.
            table.erase(&id).await?;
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
            if !table.put_if(&decided, Some(&row)).await? {
                return Err(Error::new("that request is not waiting any more"));
            }
        }
        emit().requests_changed();
        // Done: the client goes back to where the person was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }

    async fn trusted(&self, page: Page) -> Result<Connection<TrustedApp>> {
        own_view_only()?;
        Ok(Table::<Trusted>::new()
            .range(page)
            .await?
            .map(|row| TrustedApp {
                account: row.account,
                app: row.app,
                since: row.since,
            }))
    }

    async fn distrust(&self, account: String, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Trusted>::new()
            .erase(&trusted_key(&account, &app))
            .await?;
        emit().trust_changed(app);
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Asked, Trusted],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Accounts, &m.method, &m.body).await
    },
}
