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
    events, size_says, tier, ApiHandler, AppEntry, AppFolder, File, Folder, GrantRequest, Place,
    Usage, WriteIf, ADD_APPROVAL_S, MAX_FILE, MAX_PLACES, STORE,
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
    /// The question of ADDING `app` in the app store (`app_grant_into`):
    /// its id is `add-<app>`, `bytes` is exactly what would be granted,
    /// and the answer is kept HERE (`status`, `at`) for the add that
    /// waits, which uses it up. An app's own question (`grant-<app>`) has
    /// none of the three: its yes is a transaction of its own.
    pub adding: bool,
    /// `decision::*`
    pub status: u8,
    /// Seconds: when the person answered.
    pub at: u64,
}
table!(GrantAsked, persistent, String, |row| row.id.clone());

/// What the person said to a question of adding an app.
pub mod decision {
    pub const WAITING: u8 = 0;
    pub const ALLOWED: u8 = 1;
    pub const DECLINED: u8 = 2;
}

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
            ..GrantAsked::default()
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
        return Err(Error::new(
            "the file store sent bytes that are not that file's",
        ));
    }
    Ok(Some((cid, bytes)))
}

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

fn store() -> appstore_client_api::files::api::Proxy<pcp::Remote> {
    appstore_client_api::files::api::Proxy(pcp::Remote::new(STORE))
}

/// WHETHER `app` IS GIVEN ITS PLACE WITH NO QUESTION, the first time it
/// uses the signed-in account's files (gofractally/psibase#2624): it has
/// no grant, the account has not ENDED one (the chain's own row, read by
/// key with the folder: it holds on every device), it asks for no more
/// than every added app is given (`ADDED_QUOTA`, 262,144 bytes), the
/// account has not said no to the app's own question on this device, and
/// THE ACCOUNT ADDED THE APP. That last is
/// the app store's answer (its plugin's, which knows an add kept on the
/// device and asks the chain for one that landed): never the app's own
/// word, and nothing a caller passes. `folder`: the app's folder as the
/// chain has it now.
///
/// What it bounds: one grant of 262,144 bytes for each app the account
/// added, which the account pays for as for its own files and ends in
/// Files like any other.
async fn approved_by_itself(app: &str, folder: &AppFolder, bytes: u64) -> Result<bool> {
    if folder.granted || folder.ended || bytes > ipfs::apps::ADDED_QUOTA {
        return Ok(false);
    }
    if Table::<GrantDeclined>::new()
        .get(&app.to_string())
        .await?
        .is_some()
    {
        return Ok(false);
    }
    store().added(app.to_string()).await
}

/// What gives an app approved by itself its place: the file store's
/// `grantFirst(app)`, leading its first write in that write's
/// transaction. It names no amount (the chain gives its own figure) and
/// the chain gives it only where the account decided nothing about the
/// app: where the account has a grant or ended one, on this device or
/// another, it does nothing. So nothing this plugin holds or misses can
/// bring back a grant the account ended, or change a quota it gave.
fn first_grant(app: AccountNumber) -> (String, Vec<u8>) {
    ("grantFirst".to_string(), psio::to_pssz(&(app,)))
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
) -> Result<(Cid, Vec<(String, Vec<u8>)>)> {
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
    // THE FIRST USE BY AN APP THE ACCOUNT ADDED, within what every added
    // app is given: no question; the grant goes first in this very
    // transaction (the chain then checks the write against it).
    let first = approved_by_itself(app, &folder, bytes.len() as u64).await?;
    if !folder.granted && !first {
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
    if first {
        actions.push(first_grant(
            AccountNumber::from_exact(app).map_err(|_| Error::new("the caller is not an app"))?,
        ));
    }
    if !stored {
        actions.push((
            "putChunks".to_string(),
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
            "setAppPath".to_string(),
            psio::to_pssz(&(app_number, names.join("/"), cid.to_string())),
        ),
        Some(was) => (
            "setAppPathIf".to_string(),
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
fn remove_action(app: &str, path: &str) -> Result<(String, Vec<u8>)> {
    let names = inside(path)?;
    if names.is_empty() {
        return Err(Error::new("name a file or folder"));
    }
    let app_number =
        AccountNumber::from_exact(app).map_err(|_| Error::new("the caller is not an app"))?;
    Ok((
        "setAppPath".to_string(),
        psio::to_pssz(&(app_number, names.join("/"), String::new())),
    ))
}

/// Adds actions of a change of the calling app's own folder to the
/// transaction that app's plugin opened (`tx`), WITH THE WORD THAT THE
/// USER ALLOWED THEM (`Allowed::Standing`). What was consulted first, by
/// both callers: the caller is an app's own plugin (`calling_app`, the
/// broker's stamp), every path is inside `apps/<that app>/`, and the
/// user's grant to that app was just read from the chain and is there.
/// The grant is the standing permission; the chain checks it and the
/// quota again in the transaction (`setAppPath`).
///
/// THE FIRST WRITE OF AN APP THE ACCOUNT ADDED has no grant to read: its
/// actions begin with `grantFirst(app)`, which rides on the same
/// word by FILES' OWN RULE and no approval of the person's
/// (`approved_by_itself`, consulted in `write_actions`: no grant yet, no
/// more bytes than every added app is given, not stopped or refused by
/// the account, and the app store's plugin says the account added the
/// app). The grant is of the CALLING app, by the broker's stamp; the
/// amount is the chain's own, and the chain gives it only where the
/// account decided nothing about the app.
async fn add_under_grant(tx: u64, actions: Vec<(String, Vec<u8>)>) -> Result<()> {
    let transaction = host::join_transaction(tx);
    for (method, data) in actions {
        transaction
            .add_allowed(method, data, host::Allowed::Standing)
            .await?;
    }
    Ok(())
}

/// The app store's own plugin is calling (the broker's stamp): nobody
/// else asks for another app's grant, or ends one, through this plugin.
fn store_calling() -> Result<()> {
    if host::sender() != STORE {
        return Err(Error::new(
            "an app's grant is given with the app, by the app store's own plugin",
        ));
    }
    Ok(())
}

/// The id of the question of adding `app`: one an app at a time.
fn add_id(app: &str) -> String {
    format!("add-{app}")
}

/// What is said where an app's listing states more than any app may be
/// given: all that "it does not fit" can mean while Files keeps no total
/// for a person.
pub fn does_not_fit(app: &str, min: u64) -> String {
    format!(
        "{} asks for {} of your files. That is more than any app may be given ({}), so it was not added.",
        pcp::apps::name_of(app),
        size_says(min),
        size_says(ipfs::apps::MAX_QUOTA)
    )
}

/// THE GRANT OF AN APP THE PERSON IS ADDING (`app_grant_into`): `grant`
/// of the larger of 262,144 bytes and `min`, for the transaction `tx`
/// the app store's plugin opened, added only on the person's word.
async fn grant_for_added(tx: u64, app: &str, min: u64) -> Result<u64> {
    store_calling()?;
    let user = user()?;
    let number = app_named(app)?;
    let app = number.to_string();
    // THE NUMBER IS FILES' OWN: the store says what the listing states,
    // and what is granted is decided here.
    let Some(quota) = ipfs::apps::added_quota(min) else {
        return Err(Error::new(does_not_fit(&app, min)));
    };
    let folder = node::app_folder(&user, &app).await?;
    if folder.granted && folder.quota >= quota {
        // It has that much already (the person's own grant, or the
        // network's for this app): nothing to add, nobody to ask.
        return Ok(folder.quota);
    }
    let name = pcp::apps::name_of(&app);
    let id = add_id(&app);
    let table = Table::<GrantAsked>::new();
    let now = pcp::now_ms() / 1000;
    if let Some(row) = table.get(&id).await? {
        // An answer is of the number that was shown, and is not kept long.
        let stands = row.bytes == quota && now.saturating_sub(row.at) <= ADD_APPROVAL_S;
        match row.status {
            // Used up BEFORE the action is added, and only by the one
            // call that finds it as it was.
            decision::ALLOWED if stands && table.erase_if(&id, &row).await? => {
                // FILES' WORD: the person said yes, in Files' own page, to exactly this (this app, these bytes),
                // and that yes is now used up. The host signs `grant` on it, unasked.
                host::join_transaction(tx)
                    .add_allowed(
                        "grant",
                        psio::to_pssz(&(number, quota)),
                        host::Allowed::Once,
                    )
                    .await?;
                emit().apps_changed();
                return Ok(quota);
            }
            decision::DECLINED if stands => {
                // No, for this add: heard once. Asked again, the question is put again.
                table.erase(&id).await?;
                emit().apps_changed();
                return Err(Error::of(
                    kind::DECLINED,
                    format!("You did not let {name} keep files for you, so it was not added."),
                ));
            }
            _ => {}
        }
    }
    table
        .put(&GrantAsked {
            id: id.clone(),
            app: app.clone(),
            origin: host::origin(),
            bytes: quota,
            tier: tier::FILES,
            adding: true,
            status: decision::WAITING,
            at: 0,
        })
        .await?;
    emit().apps_changed();
    // Shown now, or not (a client where nobody can be shown it from here):
    // the question is on record either way.
    let service = host::service();
    let _ = host::present("request", id.clone()).await;
    Err(Error::needs_user(
        &service,
        &id,
        format!(
            "{name} would keep up to {} in your files. Files asks you before it is added.",
            size_says(quota)
        ),
    ))
}

/// THE END OF THE GRANT OF AN APP THE PERSON IS REMOVING
/// (`app_revoke_into`): `revoke`, for the transaction `tx` the app
/// store's plugin opened.
async fn revoke_for_removed(tx: u64, app: &str) -> Result<()> {
    store_calling()?;
    let user = user()?;
    let number = app_named(app)?;
    let app = number.to_string();
    // A question of adding it that still waits is over.
    Table::<GrantAsked>::new().erase(&add_id(&app)).await?;
    if !node::app_folder(&user, &app).await?.granted {
        return Ok(());
    }
    // FILES' WORD, ON FILES' OWN RULE and no approval of the person's: `revoke` gives nothing away. It ends what
    // one app may write into the person's files, deletes nothing, moves nothing, and the person gives the grant
    // back in Files whenever they like. It is added only for the app store's plugin (`store_calling`), in the
    // transaction of the person's own Remove. The host has no word of its own for "the owning app's rule allows
    // it": `once` is used until it has (as relay's `register_from`).
    host::join_transaction(tx)
        .add_allowed("revoke", psio::to_pssz(&(number,)), host::Allowed::Once)
        .await?;
    emit().apps_changed();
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
        // An app the account added, asking for no more than every added
        // app is given: it may write now (its first write carries the
        // grant), and nobody is asked.
        if approved_by_itself(&app, &folder, bytes).await? {
            return Ok(Usage {
                granted: true,
                quota: ipfs::apps::ADDED_QUOTA,
                used: folder.used,
            });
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

    async fn app_write_into(&self, tx: u64, path: String, bytes: Vec<u8>) -> Result<[u8; 36]> {
        let app = calling_app()?;
        let (cid, actions) = write_actions(&app, &path, bytes, None).await?;
        add_under_grant(tx, actions).await?;
        // THE ACCOUNT'S ADDS THAT HAVE NOT REACHED THE CHAIN ride this
        // transaction, which the account itself is making: the app
        // store's plugin adds them (its own actions, on its own word).
        // If it cannot be asked the write is not held up for it: the adds
        // stay kept there and ride another transaction.
        let _ = store().pending_into(tx).await;
        Ok(cid.to_bytes())
    }

    async fn app_remove_from(&self, tx: u64, path: String) -> Result<()> {
        let app = calling_app()?;
        let action = remove_action(&app, &path)?;
        // The grant is what lets the app change its folder (the chain
        // refuses a `setAppPath` without one): with none, nothing is added
        // to the caller's transaction, which that action would undo whole.
        if !node::app_folder(&user()?, &app).await?.granted {
            return Err(Error::new(NO_GRANT));
        }
        add_under_grant(tx, vec![action]).await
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

    // ---- the app store's plugin ----

    async fn app_grant_into(&self, tx: u64, app: String, min: u64) -> Result<u64> {
        grant_for_added(tx, &app, min).await
    }

    async fn app_revoke_into(&self, tx: u64, app: String) -> Result<()> {
        revoke_for_removed(tx, &app).await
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
        transaction.add("grant", psio::to_pssz(&(number, quota)));
        let applied = transaction.submit().await?;
        Table::<GrantDeclined>::new().erase(&app).await?;
        emit().apps_changed();
        Ok(applied.id)
    }

    async fn app_end(&self, app: String, delete: bool) -> Result<String> {
        own_view()?;
        let user = user()?;
        let number = app_named(&app)?;
        let folder = node::app_folder(&user, &app).await?;
        let mut transaction = host::transaction();
        transaction.add("revoke", psio::to_pssz(&(number,)));
        if delete && folder.used > 0 {
            transaction.add("unpin", psio::to_pssz(&(format!("/{APPS}/{app}"),)));
        }
        // (STOPPED BY THE ACCOUNT'S OWN HAND is the chain's row: `revoke` says the account ended it, and neither
        // `grantFirst` nor this plugin gives it again, on any device. Nothing of it is kept here.)
        let applied = transaction.submit().await?;
        emit().apps_changed();
        Ok(applied.id)
    }

    async fn grant_request(&self, id: String) -> Result<Option<GrantRequest>> {
        own_view()?;
        // (A question of adding an app that was answered waits for nobody: it is kept only for the add.)
        let Some(row) = Table::<GrantAsked>::new()
            .get(&id)
            .await?
            .filter(|row| row.status == decision::WAITING)
        else {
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
            adding: row.adding,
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
        if row.adding {
            // THE ONE QUESTION OF AN ADD: nothing is sent from here. The
            // answer is kept for the add that waits (`grant_for_added`),
            // which sends the app's `add` and this `grant` as one
            // transaction or neither.
            if row.status != decision::WAITING {
                return Err(Error::new("that request is not waiting any more"));
            }
            if allow && quota != row.bytes {
                return Err(Error::new(
                    "an app is added with exactly what was shown: change the amount in Files afterwards",
                ));
            }
            Table::<GrantAsked>::new()
                .put(&GrantAsked {
                    status: if allow {
                        decision::ALLOWED
                    } else {
                        decision::DECLINED
                    },
                    at: pcp::now_ms() / 1000,
                    ..row
                })
                .await?;
            emit().apps_changed();
            return host::dismiss(id).await;
        }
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
