//! An app's folder in a user's files: `api::apps` says what; this is how.
//!
//! WHO IS CALLING is the host's word: `host::sender()` is `<app>` for that
//! app's plugin (the broker's stamp). Nothing a caller passes names an app,
//! and every path is made here as `/apps/<that app>/<its path>`.
//!
//! A WRITE is one transaction of the user's: the file's one chunk (if the
//! store lacks it) and `setAppPath`, which checks the grant and the quota
//! on chain. It is sent under the user's grant (`submit_under`), so nobody
//! is asked each time; the host signs it unasked only in exactly that
//! shape, for the app whose page asked (Supervisor `host/consent.ts`,
//! APP FOLDER).
//!
//! THE QUESTION ("<app> asks to store up to N in your files") is this
//! app's own page's (`/approve.html`): the request is written down, the
//! host is asked to show the page, and the caller is told `needs-user`.

use crate::api::apps::{
    events, tier, ApiHandler, AppEntry, AppFolder, GrantRequest, Usage, MAX_FILE,
};
use crate::node;
use ipfs_core::{self as core, Cid};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Error, Notify, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// The folder of an account's files that is kept for apps (the service's `apps::APPS`).
pub const APPS: &str = ipfs::apps::APPS;
/// What the permission is called where a host shows it.
pub const PERMISSION: &str = "store in its own folder of your files, within the quota you gave it";

/// An app's question that waits for the user. Kept by the host: it is
/// still there when the plugin starts again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GrantAsked {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub bytes: u64,
    pub tier: u8,
}
table!(GrantAsked, persistent, String, |row| row.id.clone());

/// The user said no to an app: it is not asked about again until the
/// user grants from the Apps list.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GrantDeclined {
    pub app: String,
    pub since: u64,
}
table!(GrantDeclined, persistent, String, |row| row.app.clone());

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// The app whose plugin is calling: never a view, never the host, never
/// this app itself.
fn calling_app() -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender)
        || sender == envelope::HOST
        || sender == host::service()
        || sender.is_empty()
    {
        return Err(Error::new(
            "an app's folder is asked for by that app's own plugin",
        ));
    }
    let app = AccountNumber::from_exact(&sender)
        .map_err(|_| Error::new("the caller is not an app"))?
        .to_string();
    Ok(app)
}

fn own_view() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Files app's own view"));
    }
    Ok(())
}

fn user() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to keep files"));
    }
    Ok(user)
}

fn only_files(of: u8) -> Result<()> {
    if of != tier::FILES {
        return Err(Error::new(
            "an app's folder is kept in the files tier only, for now",
        ));
    }
    Ok(())
}

/// A path inside an app's folder, as its names: none that leaves it.
fn inside(path: &str) -> Result<Vec<String>> {
    let names = core::split_path(path).map_err(Error::new)?;
    if names.iter().any(|name| *name == "." || *name == "..") {
        return Err(Error::new("a path inside the app's folder has no . or .."));
    }
    Ok(names.into_iter().map(str::to_string).collect())
}

fn full(app: &str, names: &[String]) -> String {
    let mut path = format!("/{APPS}/{app}");
    for name in names {
        path.push('/');
        path.push_str(name);
    }
    path
}

fn usage_of(folder: &AppFolder) -> Usage {
    Usage {
        granted: folder.granted,
        quota: folder.quota,
        used: folder.used,
    }
}

/// The request is written down, the host is asked to show this app's
/// page for it, and the caller is told that the user decides.
async fn ask_user(app: &str, bytes: u64, of: u8) -> Result<Usage> {
    if Table::<GrantDeclined>::new()
        .get(&app.to_string())
        .await?
        .is_some()
    {
        return Err(Error::of(
            kind::DECLINED,
            format!("you did not let {app} keep files for you"),
        ));
    }
    // One question an app at a time: the one that waits is the one shown again.
    let id = format!("grant-{app}");
    Table::<GrantAsked>::new()
        .put(&GrantAsked {
            id: id.clone(),
            app: app.to_string(),
            origin: host::origin(),
            bytes,
            tier: of,
        })
        .await?;
    emit().apps_changed();
    let service = host::service();
    let _ = host::present("request", id.clone()).await;
    Err(Error::needs_user(
        &service,
        &id,
        format!("whether {app} may keep files for you is yours to decide, in Files"),
    ))
}

/// A file's bytes by its path in an account's files; none: not there.
async fn read_at(account: &str, path: &str) -> Result<Option<Vec<u8>>> {
    let Some(found) = node::resolve(account, path).await? else {
        return Ok(None);
    };
    let Some(cid) = Cid::parse(&found.handle) else {
        return Err(Error::new(
            "the file store named a file by something that is not a content id",
        ));
    };
    if !found.encoding.is_empty() || !cid.is_raw() {
        return Err(Error::new(
            "that file is larger than an app's folder hands out in one piece (1,048,576 bytes)",
        ));
    }
    let bytes = node::chunk(&cid).await?;
    if core::sha256(&bytes) != cid.digest {
        return Err(Error::new(
            "the file store sent bytes that are not that file's",
        ));
    }
    Ok(Some(bytes))
}

pub struct Apps;

impl ApiHandler for Apps {
    async fn app_request(&self, of: u8, bytes: u64) -> Result<Usage> {
        let app = calling_app()?;
        only_files(of)?;
        let folder = node::app_folder(&user()?, &app).await?;
        if folder.granted {
            return Ok(usage_of(&folder));
        }
        ask_user(&app, bytes, of).await
    }

    async fn app_usage(&self, of: u8) -> Result<Usage> {
        let app = calling_app()?;
        only_files(of)?;
        Ok(usage_of(&node::app_folder(&user()?, &app).await?))
    }

    async fn app_list(&self, path: String) -> Result<Option<Vec<AppEntry>>> {
        let app = calling_app()?;
        let at = full(&app, &inside(&path)?);
        let user = user()?;
        let mut entries = Vec::new();
        let mut after = String::new();
        for _ in 0..core::MAX_ENTRIES.div_ceil(200) {
            let Some(page) = node::folder(&user, &at, &after, None).await? else {
                return Ok(None);
            };
            entries.extend(page.entries.into_iter().map(|entry| AppEntry {
                name: entry.name,
                kind: entry.kind,
                size: entry.size,
            }));
            if !page.more {
                break;
            }
            after = page.end;
        }
        Ok(Some(entries))
    }

    async fn app_read(&self, path: String) -> Result<Option<Vec<u8>>> {
        let app = calling_app()?;
        let names = inside(&path)?;
        if names.is_empty() {
            return Err(Error::new("name a file"));
        }
        read_at(&user()?, &full(&app, &names)).await
    }

    async fn app_write(&self, path: String, bytes: Vec<u8>) -> Result<()> {
        let app = calling_app()?;
        let names = inside(&path)?;
        let Some(last) = names.last() else {
            return Err(Error::new("name a file"));
        };
        if last.ends_with(core::BR_ENDING) {
            return Err(Error::new(
                "a name ending .br is for a file stored compressed: choose another",
            ));
        }
        if bytes.len() > MAX_FILE {
            return Err(Error::new(
                "a file of an app's folder is at most 1,048,576 bytes, for now",
            ));
        }
        let user = user()?;
        let folder = node::app_folder(&user, &app).await?;
        if !folder.granted {
            ask_user(&app, bytes.len() as u64, tier::FILES).await?;
        }
        // One chunk, kept where every node has it and a transaction can
        // read it: small, and never missing.
        let digest = core::sha256(&bytes);
        let cid = Cid::raw(digest);
        let stored = node::have(&[cid], core::OBJECTIVE)
            .await?
            .first()
            .copied()
            .unwrap_or(false);
        let mut transaction = host::transaction();
        if !stored {
            transaction.add(
                "putChunks",
                psio::to_pssz(&(
                    vec![ipfs::ChunkIn {
                        hash: digest.into(),
                        data: bytes,
                    }],
                    core::OBJECTIVE,
                )),
            );
        }
        let app_number =
            AccountNumber::from_exact(&app).map_err(|_| Error::new("the caller is not an app"))?;
        transaction.add(
            "setAppPath",
            psio::to_pssz(&(app_number, names.join("/"), cid.to_string())),
        );
        transaction
            .submit_under(format!("{app}: {PERMISSION}"))
            .await?;
        emit().apps_changed();
        Ok(())
    }

    async fn app_remove(&self, path: String) -> Result<()> {
        let app = calling_app()?;
        let names = inside(&path)?;
        if names.is_empty() {
            return Err(Error::new("name a file or folder"));
        }
        user()?;
        let app_number =
            AccountNumber::from_exact(&app).map_err(|_| Error::new("the caller is not an app"))?;
        let mut transaction = host::transaction();
        transaction.add(
            "setAppPath",
            psio::to_pssz(&(app_number, names.join("/"), String::new())),
        );
        transaction
            .submit_under(format!("{app}: {PERMISSION}"))
            .await?;
        emit().apps_changed();
        Ok(())
    }

    async fn app_read_of(&self, account: String, path: String) -> Result<Option<Vec<u8>>> {
        let app = calling_app()?;
        let names = inside(&path)?;
        if names.is_empty() {
            return Err(Error::new("name a file"));
        }
        let account = AccountNumber::from_exact(&account)
            .map_err(|_| Error::new(format!("{account} is not an account")))?
            .to_string();
        read_at(&account, &full(&app, &names)).await
    }

    // ---- the Files app's own view ----

    async fn app_folders(&self) -> Result<Vec<AppFolder>> {
        own_view()?;
        node::app_folders(&user()?).await
    }

    async fn app_set_quota(&self, app: String, quota: u64) -> Result<String> {
        own_view()?;
        user()?;
        let number = AccountNumber::from_exact(&app)
            .map_err(|_| Error::new(format!("{app} is not an app")))?;
        let mut transaction = host::transaction();
        transaction.add("grant", psio::to_pssz(&(number, quota)));
        let applied = transaction.submit().await?;
        Table::<GrantDeclined>::new().erase(&app).await?;
        emit().apps_changed();
        Ok(applied.id)
    }

    async fn app_end(&self, app: String, delete: bool) -> Result<String> {
        own_view()?;
        let user = user()?;
        let number = AccountNumber::from_exact(&app)
            .map_err(|_| Error::new(format!("{app} is not an app")))?;
        let folder = node::app_folder(&user, &app).await?;
        let mut transaction = host::transaction();
        transaction.add("revoke", psio::to_pssz(&(number,)));
        if delete && folder.used > 0 {
            transaction.add("unpin", psio::to_pssz(&(format!("/{APPS}/{app}"),)));
        }
        let applied = transaction.submit().await?;
        emit().apps_changed();
        Ok(applied.id)
    }

    async fn grant_request(&self, id: String) -> Result<Option<GrantRequest>> {
        own_view()?;
        let Some(row) = Table::<GrantAsked>::new().get(&id).await? else {
            return Ok(None);
        };
        let used = node::app_folder(&user()?, &row.app)
            .await
            .map(|folder| folder.used)
            .unwrap_or(0);
        Ok(Some(GrantRequest {
            id: row.id,
            app: row.app,
            origin: row.origin,
            bytes: row.bytes,
            tier: row.tier,
            used,
        }))
    }

    async fn grant_answer(&self, id: String, quota: u64, allow: bool) -> Result<()> {
        // The decision is the user's, made in this app's own page: no
        // other app's plugin and no other app's page can give it.
        own_view()?;
        user()?;
        let Some(row) = Table::<GrantAsked>::new().get(&id).await? else {
            return Err(Error::new("that request is not waiting any more"));
        };
        if allow {
            let number = AccountNumber::from_exact(&row.app)
                .map_err(|_| Error::new("the app that asked is not an account"))?;
            // The grant is the user's own action, on chain: that row, and
            // nothing kept here, is what lets the app write.
            let mut transaction = host::transaction();
            transaction.add("grant", psio::to_pssz(&(number, quota)));
            transaction.submit().await?;
            Table::<GrantDeclined>::new().erase(&row.app).await?;
        } else {
            Table::<GrantDeclined>::new()
                .put(&GrantDeclined {
                    app: row.app.clone(),
                    since: pcp::now_ms() / 1000,
                })
                .await?;
        }
        Table::<GrantAsked>::new().erase(&id).await?;
        emit().apps_changed();
        // Done: the host takes the page away, and the call that needed
        // this is delivered once more.
        host::dismiss(id).await
    }
}
