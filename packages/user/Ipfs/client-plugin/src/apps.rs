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
    events, tier, ApiHandler, AppEntry, AppFolder, File, Folder, GrantRequest, Place, Usage,
    WriteIf, MAX_FILE, MAX_PLACES, MAX_READ_ID,
};
use crate::node;
use ipfs_core::{self as core, Cid};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, method, table, Error, MethodNumber, Notify, Result, Table,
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

/// An app the Files page names, as its number. The null account (an
/// empty text reads as it) is no app: nothing is granted to it or ended.
fn app_named(app: &str) -> Result<AccountNumber> {
    AccountNumber::from_exact(app)
        .ok()
        .filter(|number| number.value != 0)
        .ok_or_else(|| Error::new(format!("{app:?} is not an app")))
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
    Ok(file_at(account, path).await?.map(|(_, bytes)| bytes))
}

/// A file's bytes by its path in an account's files, WITH THE ID THE PATH
/// NAMED when it was read (the bytes are checked against it); none: not there.
async fn file_at(account: &str, path: &str) -> Result<Option<(Cid, Vec<u8>)>> {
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
        return Err(Error::new(NOT_THAT_FILE));
    }
    Ok(Some((cid, bytes)))
}

const NOT_THAT_FILE: &str = "the file store sent bytes that are not that file's";

// What `app_read_id` refuses, each in its own words (gofractally/psibase#2982).
const NOT_AN_ID: &str = "that is not a content id";
const NOT_ONE_CHUNK: &str =
    "a file is read by its id only where it is one chunk: that id names a file of several, or a folder";
const NOT_A_MOST: &str = "say the most bytes to read: 1 to 1,048,576";
const TOO_LARGE: &str = "that file is larger than the most asked for";

/// The entries of the folder at the full path `at` of an account's
/// files, each with its content id; none: no folder is there. An entry
/// the store names by something that is not a content id is a fault of
/// the whole list.
async fn list_at(account: &str, at: &str) -> Result<Option<Vec<AppEntry>>> {
    let mut entries = Vec::new();
    let mut after = String::new();
    for _ in 0..core::MAX_ENTRIES.div_ceil(200) {
        let Some(page) = node::folder(account, at, &after, None).await? else {
            return Ok(None);
        };
        for entry in page.entries {
            entries.push(entry_of(entry)?);
        }
        if !page.more {
            break;
        }
        after = page.end;
    }
    Ok(Some(entries))
}

/// The folder at the full path `at` of an account's files: ITS id and
/// its entries, both from the node's one read of the folder (the folder
/// query answers the id of the folder it lists). A folder of more than a
/// page is read in pages, and every page says the folder's id: a page of
/// another id is a page of another folder (something was stored there
/// meanwhile), and the call is refused, never answered with the entries
/// of one folder under the id of another. None: no folder is there.
async fn folder_at(account: &str, at: &str) -> Result<Option<Folder>> {
    let mut entries = Vec::new();
    let mut after = String::new();
    let mut id: Option<Cid> = None;
    for _ in 0..core::MAX_ENTRIES.div_ceil(200) {
        let Some(page) = node::folder(account, at, &after, None).await? else {
            if id.is_some() {
                return Err(Error::new(CHANGED));
            }
            return Ok(None);
        };
        let Some(of) = Cid::parse(&page.id).filter(|of| !of.is_raw()) else {
            return Err(Error::new(
                "the file store named a folder by something that is not a folder's content id",
            ));
        };
        if *id.get_or_insert(of) != of {
            return Err(Error::new(CHANGED));
        }
        for entry in page.entries {
            entries.push(entry_of(entry)?);
        }
        if !page.more {
            break;
        }
        after = page.end;
    }
    Ok(id.map(|id| Folder {
        id: id.to_bytes(),
        entries,
    }))
}

/// A folder read in pages had another id at a later page.
const CHANGED: &str = "that folder changed while it was read: ask again";

/// An entry as the node lists it, with its content id in binary.
fn entry_of(entry: crate::api::Entry) -> Result<AppEntry> {
    let Some(cid) = Cid::parse(&entry.handle) else {
        return Err(Error::new(
            "the file store named a file by something that is not a content id",
        ));
    };
    Ok(AppEntry {
        name: entry.name,
        kind: entry.kind,
        size: entry.size,
        id: cid.to_bytes(),
    })
}

/// A place of `app`'s folder in an account's files, as the node is asked
/// for it: the account as the text of its NUMBER (so a name and the text
/// of a hashed name's number are one account), and the full path, which
/// is inside `apps/<app>/` whatever `path` says. Refused: an account
/// that cannot be one, a path that cannot be a path inside the folder.
fn place_of(app: &str, account: &str, path: &str) -> Result<(String, String)> {
    let number = AccountNumber::from_exact(account)
        .ok()
        .filter(|number| number.value != 0)
        .ok_or_else(|| Error::new(format!("{account:?} is not an account")))?;
    Ok((number.to_string(), full(app, &inside(path)?)))
}

/// The content ids at `places` of `app`'s folder. EVERY place is read
/// before the node is asked anything: one that cannot be a place refuses
/// the call, and so does a list longer than the cap (nothing is cut).
async fn ids_at(app: &str, places: &[Place]) -> Result<Vec<Option<[u8; 36]>>> {
    if places.len() > MAX_PLACES {
        return Err(Error::new(format!(
            "at most {MAX_PLACES} places in one question ({} asked)",
            places.len()
        )));
    }
    let mut asked = Vec::with_capacity(places.len());
    for (at, place) in places.iter().enumerate() {
        asked.push(
            place_of(app, &place.account, &place.path)
                .map_err(|refusal| Error::new(format!("place {}: {}", at + 1, refusal.text())))?,
        );
    }
    Ok(node::ids(&asked)
        .await?
        .into_iter()
        .map(|found| found.map(|cid| cid.to_bytes()))
        .collect())
}

/// What the chain says of a `setAppPath` with no grant.
const NO_GRANT: &str = "that app has no grant to store in your files";

/// The actions of a write into `app`'s folder of the signed-in user's
/// files, and the file's id: the file's one chunk (if the store lacks
/// it) and `setAppPath`. Everything that decides whether the app may
/// write is here, for `app_write`, `app_write_if` and `app_write_into`
/// alike: the path is inside the app's folder, the file is one chunk, and
/// THE USER'S GRANT IS THERE (read from the chain now); with none, the
/// user is asked in the Files app's own page and the caller is told
/// `needs-user`.
///
/// `was`: none for a write that says nothing of what its writer read
/// (`setAppPath`); otherwise what the writer read at the path, an id or
/// nothing, and the write is the one the chain refuses where that is not
/// what is there (`setAppPathIf`).
async fn write_actions(
    app: &str,
    path: &str,
    bytes: Vec<u8>,
    was: Option<Option<Cid>>,
) -> Result<(Cid, Vec<(MethodNumber, Vec<u8>)>)> {
    let names = inside(path)?;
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
    let folder = node::app_folder(&user, app).await?;
    if !folder.granted {
        ask_user(app, bytes.len() as u64, tier::FILES).await?;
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
    let mut actions = Vec::new();
    if !stored {
        actions.push((
            method!("putChunks"),
            psio::to_pssz(&(
                vec![ipfs::ChunkIn {
                    hash: digest.into(),
                    data: bytes,
                }],
                core::OBJECTIVE,
            )),
        ));
    }
    let app_number =
        AccountNumber::from_exact(app).map_err(|_| Error::new("the caller is not an app"))?;
    actions.push(match was {
        None => (
            method!("setAppPath"),
            psio::to_pssz(&(app_number, names.join("/"), cid.to_string())),
        ),
        Some(was) => (
            method!("setAppPathIf"),
            set_app_path_if_args(app_number, &names.join("/"), &cid, was.as_ref()),
        ),
    });
    Ok((cid, actions))
}

/// THE BYTES OF `setAppPathIf`'s ARGUMENTS as this plugin sends them: the
/// one place they are packed. A client's host reads these very bytes
/// before it signs the write unasked (Supervisor `host/transaction.ts`,
/// `setAppPathIfOf`), in another language: what is packed here for one
/// fixed example, with `was` an id and with none, is kept as a file that
/// both sides are held to (`set-app-path-if.vectors.json` beside that
/// reader; this crate's test `tests/apps.rs` writes or compares it).
pub fn set_app_path_if_args(
    app: AccountNumber,
    path: &str,
    id: &Cid,
    was: Option<&Cid>,
) -> Vec<u8> {
    psio::to_pssz(&(
        app,
        path.to_string(),
        id.to_string(),
        was.map(|was| was.to_string()),
    ))
}

/// Whether a failure of the transaction of a conditional write is THE
/// CHAIN'S REFUSAL "not what the writer read": of the kind `chain`, with
/// the service's fixed words (`core::CHANGED_SINCE_READ`, the words of no
/// other failure) in what the host relays. Nothing is read out of the text.
fn refused_as_changed(error: &Error) -> bool {
    error.kind() == kind::CHAIN && error.text().contains(core::CHANGED_SINCE_READ)
}

/// The content id at the full path `at` of `user`'s files now, by one
/// query that reads no file; none: nothing is there.
async fn id_now(user: &str, at: &str) -> Result<Option<Cid>> {
    Ok(node::ids(&[(user.to_string(), at.to_string())])
        .await?
        .first()
        .copied()
        .flatten())
}

/// The action that takes `path` out of `app`'s folder.
fn remove_action(app: &str, path: &str) -> Result<(MethodNumber, Vec<u8>)> {
    let names = inside(path)?;
    if names.is_empty() {
        return Err(Error::new("name a file or folder"));
    }
    let app_number =
        AccountNumber::from_exact(app).map_err(|_| Error::new("the caller is not an app"))?;
    Ok((
        method!("setAppPath"),
        psio::to_pssz(&(app_number, names.join("/"), String::new())),
    ))
}

/// Adds actions of a change of the calling app's own folder to the
/// transaction that app's plugin has open, WITH THE WORD THAT THE
/// USER ALLOWED THEM (`Allowed::Standing`). What was consulted first, by
/// both callers: the caller is an app's own plugin (`calling_app`, the
/// broker's stamp), every path is inside `apps/<that app>/`, and the
/// user's grant to that app was just read from the chain and is there.
/// The grant is the standing permission; the chain checks it and the
/// quota again in the transaction (`setAppPath`).
async fn add_under_grant(actions: Vec<(MethodNumber, Vec<u8>)>) -> Result<()> {
    let transaction = host::join_callers_transaction().await?;
    for (method, data) in actions {
        transaction
            .add_allowed(method, data, host::Allowed::Standing)
            .await?;
    }
    Ok(())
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
        list_at(&user()?, &at).await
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
        let (_, actions) = write_actions(&app, &path, bytes, None).await?;
        let mut transaction = host::transaction();
        for (method, data) in actions {
            transaction.add(method, data);
        }
        transaction
            .submit_under(format!("{app}: {PERMISSION}"))
            .await?;
        emit().apps_changed();
        Ok(())
    }

    async fn app_file(&self, path: String) -> Result<Option<File>> {
        let app = calling_app()?;
        let names = inside(&path)?;
        if names.is_empty() {
            return Err(Error::new("name a file"));
        }
        Ok(file_at(&user()?, &full(&app, &names))
            .await?
            .map(|(cid, bytes)| File {
                id: cid.to_bytes(),
                bytes,
            }))
    }

    async fn app_write_if(
        &self,
        path: String,
        bytes: Vec<u8>,
        was: Option<[u8; 36]>,
    ) -> Result<WriteIf> {
        let app = calling_app()?;
        let was = match was {
            None => None,
            Some(id) => Some(
                Cid::from_bytes(&id)
                    .ok_or_else(|| Error::new("what the writer read is not a content id"))?,
            ),
        };
        if inside(&path)?.is_empty() {
            return Err(Error::new("name a file"));
        }
        let (account, at) = place_of(&app, &user()?, &path)?;
        let changed = |now: Option<Cid>| WriteIf::Changed(now.map(|now| now.to_bytes()));
        // What is there already differs from what the writer read: said at once, and nothing is sent.
        let now = id_now(&account, &at).await?;
        if now != was {
            return Ok(changed(now));
        }
        let (cid, actions) = write_actions(&app, &path, bytes, Some(was)).await?;
        let mut transaction = host::transaction();
        for (method, data) in actions {
            transaction.add(method, data);
        }
        match transaction
            .submit_under(format!("{app}: {PERMISSION}"))
            .await
        {
            Ok(_) => {
                emit().apps_changed();
                Ok(WriteIf::Written(cid.to_bytes()))
            }
            // Somebody wrote between the read above and the transaction: the chain refused it. What is there
            // now is read once more for the answer; whether to write again is the caller's to decide.
            Err(error) if refused_as_changed(&error) => Ok(changed(id_now(&account, &at).await?)),
            Err(error) => Err(error),
        }
    }

    async fn app_remove(&self, path: String) -> Result<()> {
        let app = calling_app()?;
        let action = remove_action(&app, &path)?;
        user()?;
        let mut transaction = host::transaction();
        transaction.add(action.0, action.1);
        transaction
            .submit_under(format!("{app}: {PERMISSION}"))
            .await?;
        emit().apps_changed();
        Ok(())
    }

    async fn app_write_into(&self, path: String, bytes: Vec<u8>) -> Result<[u8; 36]> {
        let app = calling_app()?;
        let (cid, actions) = write_actions(&app, &path, bytes, None).await?;
        add_under_grant(actions).await?;
        Ok(cid.to_bytes())
    }

    async fn app_remove_from(&self, path: String) -> Result<()> {
        let app = calling_app()?;
        let action = remove_action(&app, &path)?;
        // The grant is what lets the app change its folder (the chain
        // refuses a `setAppPath` without one): with none, nothing is added
        // to the caller's transaction, which that action would undo whole.
        if !node::app_folder(&user()?, &app).await?.granted {
            return Err(Error::new(NO_GRANT));
        }
        add_under_grant(vec![action]).await
    }

    async fn app_read_of(&self, account: String, path: String) -> Result<Option<Vec<u8>>> {
        let app = calling_app()?;
        let names = inside(&path)?;
        if names.is_empty() {
            return Err(Error::new("name a file"));
        }
        let (account, at) = place_of(&app, &account, &names.join("/"))?;
        read_at(&account, &at).await
    }

    async fn app_folder(&self, path: String) -> Result<Option<Folder>> {
        let app = calling_app()?;
        let at = full(&app, &inside(&path)?);
        folder_at(&user()?, &at).await
    }

    async fn app_folder_of(&self, account: String, path: String) -> Result<Option<Folder>> {
        let app = calling_app()?;
        let (account, at) = place_of(&app, &account, &path)?;
        folder_at(&account, &at).await
    }

    async fn app_ids_of(&self, places: Vec<Place>) -> Result<Vec<Option<[u8; 36]>>> {
        ids_at(&calling_app()?, &places).await
    }

    async fn app_id_of(&self, account: String, path: String) -> Result<Option<[u8; 36]>> {
        let app = calling_app()?;
        Ok(ids_at(&app, &[Place { account, path }])
            .await?
            .first()
            .copied()
            .flatten())
    }

    async fn app_read_id(&self, id: [u8; 36], most: u32) -> Result<Option<Vec<u8>>> {
        calling_app()?;
        // (Everything that can be refused from what the caller said is
        // refused before the store is asked anything.)
        let cid = Cid::from_bytes(&id).ok_or_else(|| Error::new(NOT_AN_ID))?;
        if !cid.is_raw() {
            return Err(Error::new(NOT_ONE_CHUNK));
        }
        if most == 0 || most as usize > MAX_READ_ID {
            return Err(Error::new(NOT_A_MOST));
        }
        // The size first: of a file that is too large, no byte is fetched.
        let Some(size) = node::file_size(&cid).await? else {
            return Ok(None);
        };
        if size > most as u64 {
            return Err(Error::new(TOO_LARGE));
        }
        // The store is believed about neither the size nor the bytes.
        let bytes = node::chunk(&cid).await?;
        if bytes.len() > most as usize {
            return Err(Error::new(TOO_LARGE));
        }
        if core::sha256(&bytes) != cid.digest {
            return Err(Error::new(NOT_THAT_FILE));
        }
        Ok(Some(bytes))
    }

    // ---- the Files app's own view ----

    async fn app_folders(&self) -> Result<Vec<AppFolder>> {
        own_view()?;
        node::app_folders(&user()?).await
    }

    async fn app_set_quota(&self, app: String, quota: u64) -> Result<String> {
        own_view()?;
        user()?;
        let number = app_named(&app)?;
        let mut transaction = host::transaction();
        transaction.add(method!("grant"), psio::to_pssz(&(number, quota)));
        let applied = transaction.submit().await?;
        Table::<GrantDeclined>::new().erase(&app).await?;
        emit().apps_changed();
        Ok(crate::id_text(&applied))
    }

    async fn app_end(&self, app: String, delete: bool) -> Result<String> {
        own_view()?;
        let user = user()?;
        let number = app_named(&app)?;
        let folder = node::app_folder(&user, &app).await?;
        let mut transaction = host::transaction();
        transaction.add(method!("revoke"), psio::to_pssz(&(number,)));
        if delete && folder.used > 0 {
            transaction.add(
                method!("unpin"),
                psio::to_pssz(&(format!("/{APPS}/{app}"),)),
            );
        }
        let applied = transaction.submit().await?;
        emit().apps_changed();
        Ok(crate::id_text(&applied))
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
            transaction.add(method!("grant"), psio::to_pssz(&(number, quota)));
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
