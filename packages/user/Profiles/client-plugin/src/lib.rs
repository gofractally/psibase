//! The profiles service's client plugin: `profiles`'s `/client/client-plugin.wasm`.
//!
//! It owns the user's decisions about who reads profiles: the persistent
//! table `Permission` (kept by the host, for this device and this user),
//! and the question that fills it. What it reads of the chain it asks of
//! its own service and keeps in its own memory (`picture`), and it answers
//! from that: a call once, a live query (`live`, the schema of `query`)
//! again whenever what it selects changes.
//!
//! THE USER'S DECISIONS ARE HELD, NOT READ AGAIN. The rows of `Permission`,
//! `Declined` and `Asked` are read once ([`decisions`]); from then on every
//! row this plugin writes or erases is folded into what is held as the host
//! confirms it ([`wrote`]), and every open query is answered again. Nothing
//! is read again because something changed, and no view is sent an event to
//! read by: the plugin has no events.
//!
//! WHO MAY CALL EACH METHOD
//!
//! | method                                   | this app's own view | another app's plugin        | anybody else |
//! |------------------------------------------|---------------------|-----------------------------|--------------|
//! | `card`                                   | yes                 | the landing page's          | no           |
//! | `live`                                   | every field         | on its own page: `permission`; `profile`, `profiles`, `provider` once the user let it | no |
//! | `profile`, `profiles`, `provider`        | yes                 | with the user's permission  | no           |
//! | `request_permission`                     | no                  | on its own page             | no           |
//! | `save`, `set_picture`, `remove_picture`  | yes                 | no                          | no           |
//! | `choose_picture`                         | yes                 | no                          | no           |
//! | `grant`, `revoke`, `ask_again`           | yes                 | no                          | no           |
//! | `answer_request`                         | yes                 | no                          | no           |
//!
//! "This app's own view": the request began in a view of this app and is
//! sent by a view. "Another app's plugin on its own page": it is sent by
//! that app's plugin, and began in that same app's view.

pub use profiles_client_api as api;

pub mod picture;
pub mod query;

use api::{ApiHandler, Profile, Words};
use picture::{Change, PictureChange, Reads};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Batch, Error, Page, Remote, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use query::{Caller, Decisions};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// An app the user let read profiles, and WHEN THEY SAID SO (`since`,
/// seconds since 1970): the user's answer, taken once. Kept by the host:
/// it outlives the program, and no other app's plugin can read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permission {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Permission, persistent, String, |row| row.app.clone());

/// A request that waits for the user's decision. Kept by the host, so
/// that it is still there if the program (or a browser's page) is not the
/// same when the user decides.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub what: String,
    pub account: String,
    pub asked_at: u64,
    /// The app's reason, in its words (`request_permission`). A trailing
    /// optional, added later: a row written before has none.
    pub why: Option<String>,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// An app the user said NO to. Kept by the host, as a permission is: the
/// app is not asked about again on this device, after a reload, signing
/// out and in, or the browser starting again, until the user changes it
/// in Profiles' own view (`grant`, `ask_again`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Declined {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Declined, persistent, String, |row| row.app.clone());

/// When Profiles last brought its question about an app in front of the
/// user (ms). Kept by the host, so that a question the user put off ("Not
/// now": the host ended the presentation with nothing decided, and tells
/// the plugin nothing) is not raised again by every call of the app: the
/// request waits in Profiles, and is raised again no sooner than
/// [`RAISE_AGAIN_MS`] later.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Raised {
    pub app: String,
    pub at: u64,
}
table!(Raised, persistent, String, |row| row.app.clone());

/// A question that was put off is not raised again sooner than this.
pub const RAISE_AGAIN_MS: u64 = 24 * 60 * 60 * 1000;

/// THE KEY WHAT THE USER DECIDED ABOUT AN APP IS KEPT UNDER (`Permission`,
/// `Declined`, `Raised`): the text of the app's NUMBER, as `grant` has
/// always written it.
///
/// An app is an account, and an account is a number. The broker names the
/// app that calls by its NAME, and for an app whose name does not fit the
/// number the text of the number is `#…` and never the name
/// (`psibase_client_plugin::names`, gofractally/psibase#2718). So every
/// text that names an app (the broker's, a view's, a row's) is turned
/// into this one before anything is kept or looked for under it, and two
/// texts of an app are never compared. (A text that is no account's is
/// its own key: nothing is ever kept for it by `grant`.)
pub(crate) fn app_key(app: &str) -> String {
    match AccountNumber::from_exact(app) {
        Ok(number) => number.to_string(),
        Err(_) => app.to_string(),
    }
}

/// The calls of one page as it opens (an app asks for every account it
/// shows, at once) are ONE question: each that comes this soon after the
/// question was raised joins it (the host holds them all for the one
/// decision) and raises nothing new.
pub const SAME_QUESTION_MS: u64 = 5_000;

/// Whether `origin` has the form the service takes (its `valid_provider`
/// is the judge; this says the plain mistakes before a transaction is made).
fn provider_form(origin: &str) -> bool {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    origin.len() <= profiles_core::MAX_PROVIDER
        && rest.is_some_and(|rest| {
            !rest.is_empty()
                && !rest.bytes().any(|c| {
                    matches!(c, b'/' | b'?' | b'#' | b'@' | b' ') || c.is_ascii_uppercase()
                })
        })
}

#[derive(Default)]
struct State {
    /// The waiting request of each app, as this instance knows it: said
    /// here BEFORE the row is written, so that calls that come together
    /// make one request and not one each.
    asked: BTreeMap<String, String>,
    /// When the question about each app was last raised, as this instance
    /// knows it (the table `Raised` says it across instances).
    raised: BTreeMap<String, u64>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// WHAT THE PLUGIN HOLDS OF THE USER'S DECISIONS; none: not read yet.
    /// Read once ([`decisions`]), then kept by [`wrote`].
    static DECISIONS: RefCell<Option<Decisions>> = const { RefCell::new(None) };
    /// How many rows this plugin wrote: a read that a write overtook is
    /// not kept.
    static WRITES: Cell<u64> = const { Cell::new(0) };
}

/// THE HOST CONFIRMED A WRITE of the user's decisions: `fold` makes the same
/// change in what is held, and every open live query is evaluated again.
/// Called after the host's answer and never before it: what is held is what
/// the rows are, not what was asked for.
fn wrote(fold: impl FnOnce(&mut Decisions)) {
    WRITES.with(|w| w.set(w.get() + 1));
    DECISIONS.with(|d| {
        if let Some(held) = d.borrow_mut().as_mut() {
            fold(held)
        }
    });
    picture::announce();
}

fn granted(row: &Permission) -> api::live::Granted {
    api::live::Granted {
        app: row.app.clone(),
        what: row.what.clone(),
        since: row.since,
    }
}

fn refused(row: &Declined) -> api::live::Granted {
    api::live::Granted {
        app: row.app.clone(),
        what: row.what.clone(),
        since: row.since,
    }
}

fn asking(row: &Asked) -> api::live::Asking {
    api::live::Asking {
        id: row.id.clone(),
        app: row.app.clone(),
        origin: row.origin.clone(),
        what: row.what.clone(),
        account: row.account.clone(),
        why: row.why.clone().unwrap_or_default(),
        asked_at: row.asked_at,
    }
}

/// `row` in its place among `rows`, which are in the order of their keys
/// (as the host's table gives them): instead of the one with its key, or new.
fn place<T>(rows: &mut Vec<T>, row: T, key: impl Fn(&T) -> &String) {
    match rows.binary_search_by(|r| key(r).as_bytes().cmp(key(&row).as_bytes())) {
        Ok(at) => rows[at] = row,
        Err(at) => rows.insert(at, row),
    }
}

async fn erase_permission(app: &String) -> Result<()> {
    Table::<Permission>::new().erase(app).await?;
    wrote(|held| held.granted.retain(|r| &r.app != app));
    Ok(())
}

async fn erase_declined(app: &String) -> Result<()> {
    Table::<Declined>::new().erase(app).await?;
    wrote(|held| held.declined.retain(|r| &r.app != app));
    Ok(())
}

async fn put_asked(row: &Asked) -> Result<()> {
    Table::<Asked>::new().put(row).await?;
    wrote(|held| place(&mut held.asked, asking(row), |r| &r.id));
    Ok(())
}

/// The user's decisions: from memory; read from the plugin's rows the first
/// time, and never again.
async fn decisions() -> Result<Decisions> {
    loop {
        if let Some(held) = DECISIONS.with(|d| d.borrow().clone()) {
            return Ok(held);
        }
        let at = WRITES.with(Cell::get);
        let all = Page::first(pcp::page::MAX_PAGE);
        let read = Decisions {
            granted: Table::<Permission>::new()
                .range(all.clone())
                .await?
                .nodes()
                .map(granted)
                .collect(),
            declined: Table::<Declined>::new()
                .range(all.clone())
                .await?
                .nodes()
                .map(refused)
                .collect(),
            asked: Table::<Asked>::new()
                .range(all)
                .await?
                .nodes()
                .map(asking)
                .collect(),
        };
        // (A row written while this was read is in it or not: read again.)
        if WRITES.with(Cell::get) == at {
            DECISIONS.with(|d| *d.borrow_mut() = Some(read));
        }
    }
}

struct Profiles;

/// The most bytes of a picture: this app's own limit, well inside the room
/// the Files app gives Profiles in a person's files (the service states no
/// size: what the person lets this app keep there is the bound).
const MAX_PICTURE: usize = 100 * 1024;

/// What a person is told of a file that is none of the four kinds of
/// picture.
const NOT_A_PICTURE: &str =
    "That file is not a picture: a picture is a PNG, JPEG, WebP or GIF image.";

/// What a person is told where they have said that Profiles may keep
/// nothing in their files (the Files app then refuses and does not ask
/// again): what is in the way, and the way to change it, in the words of
/// the Files page.
const FILES_NOT_ALLOWED: &str = "Profiles is not allowed to keep a picture in your files. Open Files, find profiles under Apps and press Allow again, then choose your picture once more.";

/// The Files app's plugin, asked for this app's folder in the user's OWN
/// files (`apps/profiles/`), where the picture is the one file
/// [`profiles_core::PICTURE_FILE`]. (It may first have to ask the user
/// whether Profiles may keep a file for them: no time of the plugin's.)
fn files() -> ipfs_client_api::apps::api::Proxy<Remote> {
    ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE).timeout(0))
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn own_view_only() -> Result<()> {
    if !own_view() {
        return Err(Error::new("this is for the Profiles app's own view"));
    }
    Ok(())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// The account `text` says. What is held of an account is held by its
/// NUMBER (see `picture`), whichever of its texts it was asked for by.
fn account_of(text: &str) -> Result<AccountNumber> {
    AccountNumber::from_exact(text).map_err(|_| Error::new(format!("{text} is not an account")))
}

/// The profile held of `account`, if the account has made one, said
/// under `name`.
fn held(account: AccountNumber, name: &str) -> Option<Profile> {
    picture::row(account)
        .filter(|row| row.found)
        .map(|row| Profile {
            account: name.to_string(),
            display_name: row.display_name,
            bio: row.bio,
            avatar: row.picture,
        })
}

/// The account's profile: from what is held while the service's events
/// are followed, from the node otherwise.
async fn read(account: &str) -> Result<Option<Profile>> {
    let account = account_of(account)?;
    picture::current(&Reads {
        profiles: [account].into(),
        ..Reads::default()
    })
    .await?;
    Ok(held(account, &account.to_string()))
}

/// The account's preferred provider: from what is held while the
/// service's events are followed, from the node otherwise.
async fn read_provider(account: &str) -> Result<String> {
    let account = account_of(account)?;
    picture::current(&Reads {
        providers: [account].into(),
        ..Reads::default()
    })
    .await?;
    Ok(picture::provider(account).unwrap_or_default())
}

/// Another app's plugin, asking for its own page: the request is sent by
/// an app's plugin (not a view, not the host, not this app) and began in
/// that same app's view. Its name.
fn app_on_its_own_page() -> Option<String> {
    let sender = host::sender();
    (sender != host::service()
        && !envelope::is_view(&sender)
        && sender != envelope::HOST
        && host::origin() == sender)
        .then_some(sender)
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

/// A new request's id: 128 random bits as 32 hex digits. It grants
/// nothing: it names a record on this device.
fn new_id() -> Result<String> {
    Ok(random_bytes()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// The waiting request of `app`: the one on record, or a new one. One for
/// an app, however often and however many at once it asks before the user
/// decided.
async fn request_of(app: &str, origin: &str, account: &str, why: Option<&str>) -> Result<String> {
    // (The request names the app as the broker did, for the user to read;
    // whose request it is, is said by the app's key.)
    let key = app_key(app);
    if let Some(id) = STATE.with(|s| s.borrow().asked.get(&key).cloned()) {
        // The request is on record. The reason the app gives now is added
        // to it where it had none.
        if let Some(why) = why {
            if let Some(row) = Table::<Asked>::new().get(&id).await? {
                if row.why.is_none() {
                    put_asked(&Asked {
                        why: Some(why.to_string()),
                        ..row
                    })
                    .await?;
                }
            }
        }
        return Ok(id);
    }
    let waiting = Table::<Asked>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?;
    let on_record = waiting
        .nodes()
        .find(|row| app_key(&row.app) == key)
        .cloned();
    if let (Some(row), Some(why)) = (&on_record, why) {
        if row.why.is_none() {
            put_asked(&Asked {
                why: Some(why.to_string()),
                ..row.clone()
            })
            .await?;
        }
    }
    let on_record = on_record.map(|row| row.id);
    // (Nothing is awaited between looking and saying: a call that came
    // meanwhile has said its id, and that is the one.)
    let made = match on_record {
        Some(id) => Some((id, false)),
        None => Some((new_id()?, true)),
    };
    let (id, new) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        match s.asked.get(&key) {
            Some(id) => (id.clone(), false),
            None => {
                let (id, new) = made.expect("one of the two");
                s.asked.insert(key.clone(), id.clone());
                (id, new)
            }
        }
    });
    if new {
        put_asked(&Asked {
            id: id.clone(),
            app: app.to_string(),
            origin: origin.to_string(),
            what: api::what::PROFILES.to_string(),
            account: account.to_string(),
            asked_at: pcp::now_ms() / 1000,
            why: why.map(str::to_string),
        })
        .await?;
    }
    Ok(id)
}

/// Whether the question about `app` is brought in front of the user by
/// this call: the first time, again a day after it was put off, and for
/// the calls that come together with one that raised it (they join the
/// same question). Otherwise the request waits in Profiles and the caller
/// is told so at once: an app cannot ask until it wears the user down.
/// (`key`: the app's, [`app_key`].)
async fn raises(key: &str) -> Result<bool> {
    let kept = Table::<Raised>::new()
        .get(&key.to_string())
        .await?
        .map(|row| row.at)
        .unwrap_or(0);
    let now = pcp::now_ms();
    let (raise, write) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let last = kept.max(s.raised.get(key).copied().unwrap_or(0));
        let since = now.saturating_sub(last);
        if last == 0 || since >= RAISE_AGAIN_MS {
            s.raised.insert(key.to_string(), now);
            (true, true)
        } else {
            (since < SAME_QUESTION_MS, false)
        }
    });
    if write {
        Table::<Raised>::new()
            .put(&Raised {
                app: key.to_string(),
                at: now,
            })
            .await?;
    }
    Ok(raise)
}

/// What is kept of a question about the app of `key` ([`app_key`]) is
/// forgotten: it was decided, or the user wants to be asked again.
async fn forget_question(key: &str) -> Result<()> {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.asked.remove(key);
        s.raised.remove(key);
    });
    Table::<Raised>::new().erase(&key.to_string()).await?;
    Ok(())
}

/// Whether `app` (another app's plugin: the broker's word for who is
/// calling) may read profiles. If the user has not said, they decide, in
/// Profiles' own view, ONCE: the request is written down, the client is
/// asked to present that view, and the caller is told `needs-user` at
/// once. Nothing waits here. Both answers are kept (`Permission`,
/// `Declined`) and neither is asked about again.
async fn allowed(app: &str, origin: &str, account: &str, why: Option<&str>) -> Result<()> {
    // (The broker's name for the app, turned into the app's key.)
    let key = app_key(app);
    if Table::<Permission>::new().get(&key).await?.is_some() {
        return Ok(());
    }
    if Table::<Declined>::new().get(&key).await?.is_some() {
        return Err(Error::of(
            kind::DECLINED,
            format!("you did not let {app} read profiles"),
        ));
    }
    let id = request_of(app, origin, account, why).await?;
    let service = host::service();
    if raises(&key).await? {
        // Shown now, or not (nobody is there; a client that cannot switch
        // views now): the request is on record either way.
        let _ = host::present("request", id.clone()).await;
    }
    Err(Error::needs_user(
        &service,
        &id,
        format!("whether {app} may read profiles is yours to decide, in {service}"),
    ))
}

/// THE USER'S OWN PICTURE, SET: ONE TRANSACTION THE USER MAKES, of two
/// apps' actions. The picture is a file of the user's own files, so the
/// Files app's plugin writes it (`app_write_into`: the file `picture` of
/// this app's folder there, in place of the one before), into the
/// transaction this plugin opened; then this app's own `setAvatar()` says
/// "the file there is my picture". Both are applied or neither: a picture
/// that the profile does not show is never stored, and the profile never
/// names a file that is not there. Its id.
///
/// THAT IT IS A PICTURE IS CHECKED HERE FIRST: the bytes begin as one of
/// the four kinds does, whatever the caller says they are. What is none of
/// them, is empty or is over the size is refused before anything is asked
/// of anybody. (The service reads how the stored file begins too, in the
/// transaction, by the same rule: only somebody who does not use this
/// plugin is refused there.)
///
/// Where the Files app does not write (the user has not let Profiles keep
/// files, or is being asked), nothing is sent and nothing is held as
/// changed.
async fn put_picture(user: &str, image: Vec<u8>, content_type: String) -> Result<String> {
    if psibase::image_content_type::parse(&content_type).is_none() {
        return Err(Error::new("a picture is a PNG, JPEG, WebP or GIF image"));
    }
    if image.is_empty() || image.len() > MAX_PICTURE {
        return Err(Error::new("a picture is at most 100 KiB"));
    }
    let Some(content_type) = profiles_core::picture_type(&image) else {
        return Err(Error::new(NOT_A_PICTURE));
    };
    let transaction = host::open_transaction().await?;
    // The file first: nothing of this app's is in the transaction, and
    // nothing is held as changed, until the Files app has taken the write.
    let wrote = files()
        .app_write_into(
            transaction.handle(),
            profiles_core::PICTURE_FILE.to_string(),
            image.clone(),
        )
        .await;
    if let Err(error) = wrote {
        let _ = transaction.drop().await;
        // The user said no to the Files app (now, or before: it then does
        // not ask again): this app's own sentence, which says what is in
        // the way and how to change it. (Any other failure is the Files
        // app's to word: where it is asking the user now, the host reads
        // its own words to lead there.)
        return Err(if error.kind() == kind::DECLINED {
            Error::new(FILES_NOT_ALLOWED)
        } else {
            error
        });
    }
    // The service's `setAvatar()`: it takes no id, and finds the file itself.
    if let Err(error) = transaction.add("setAvatar", psio::to_pssz(&())).await {
        let _ = transaction.drop().await;
        return Err(error);
    }
    let change = picture::begin(Change {
        picture: Some(PictureChange::Set {
            content_type: content_type.to_string(),
            image,
        }),
        ..Change::default()
    });
    let applied = match transaction.submit().await {
        Ok(applied) => applied,
        Err(error) => {
            picture::drop_change(change);
            return Err(error);
        }
    };
    // What is held of the user now has a picture, at the one address
    // the service serves it from; the rest is as it was.
    picture::confirm(change, user, applied.block.clone());
    Ok(applied.id)
}

/// THE USER'S OWN PICTURE, TAKEN DOWN: ONE TRANSACTION, and one that can
/// always be made. This app's own `removeAvatar()` is what takes it down
/// (the profile then has no picture, whatever is in the user's files).
/// The file goes with it, in the same transaction, only WHERE THE FILES
/// APP CAN TAKE IT OUT: it is still there, and the user still lets
/// Profiles change its folder. Otherwise the file is left as it is (it is
/// the user's, and theirs to delete in Files) and the picture is taken
/// down all the same. Its id.
async fn drop_picture(user: &str) -> Result<String> {
    let transaction = host::open_transaction().await?;
    let added = async {
        let there = files()
            .app_id_of(user.to_string(), profiles_core::PICTURE_FILE.to_string())
            .await?
            .is_some();
        if there
            && files()
                .app_usage(ipfs_client_api::apps::tier::FILES)
                .await?
                .granted
        {
            files()
                .app_remove_from(
                    transaction.handle(),
                    profiles_core::PICTURE_FILE.to_string(),
                )
                .await?;
        }
        // The service's `removeAvatar()`.
        transaction.add("removeAvatar", psio::to_pssz(&())).await
    }
    .await;
    if let Err(error) = added {
        let _ = transaction.drop().await;
        return Err(error);
    }
    let change = picture::begin(Change {
        picture: Some(PictureChange::Removed),
        ..Change::default()
    });
    let applied = match transaction.submit().await {
        Ok(applied) => applied,
        Err(error) => {
            picture::drop_change(change);
            return Err(error);
        }
    };
    picture::confirm(change, user, applied.block.clone());
    Ok(applied.id)
}

impl ApiHandler for Profiles {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Profiles".to_string(),
            ..Default::default()
        };
        let user = host::user();
        if user.is_empty() {
            card.lines.push("Sign in to say who you are".to_string());
            return Ok(card);
        }
        card.lines.push(
            match read(&user)
                .await?
                .map(|p| p.display_name)
                .filter(|name| !name.is_empty())
            {
                Some(name) => format!("You are {name}"),
                None => "You have no display name yet".to_string(),
            },
        );
        let waiting = Table::<Asked>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .edges
            .len();
        if waiting > 0 {
            card.notice = format!("{waiting} asking to read profiles: yours to decide");
        }
        Ok(card)
    }

    async fn profile(&self, account: String) -> Result<Option<Profile>> {
        let sender = host::sender();
        if own_view() {
            return read(&account).await;
        }
        // Another app's plugin. (A view reaches only its own app's plugin,
        // so a sender that is a view here is this app's own, handled above.)
        if envelope::is_view(&sender) || sender == envelope::HOST {
            return Err(Error::new("a profile is asked for by an app's plugin"));
        }
        signed_in()?;
        allowed(&sender, &host::origin(), &account, None).await?;
        read(&account).await
    }

    async fn profiles(&self, accounts: Vec<String>) -> Result<Vec<Profile>> {
        if accounts.len() > profiles_client_api::MAX_PROFILES {
            return Err(Error::new(format!(
                "at most {} profiles are read in one call",
                profiles_client_api::MAX_PROFILES
            )));
        }
        let sender = host::sender();
        if !own_view() {
            if envelope::is_view(&sender) || sender == envelope::HOST {
                return Err(Error::new("a profile is asked for by an app's plugin"));
            }
            signed_in()?;
            // One decision for the whole call (and one request on record,
            // named by the first account asked for).
            let Some(first) = accounts.first() else {
                return Ok(Vec::new());
            };
            allowed(&sender, &host::origin(), first, None).await?;
        }
        // A name that is no account has no profile: the entry is empty,
        // and the others are still answered. All of them are one read.
        // (Each is held by its account's number and answered under the
        // text it was asked for by.)
        let named = |account: &String| AccountNumber::from_exact(account).ok();
        picture::current(&Reads {
            profiles: accounts.iter().filter_map(named).collect(),
            ..Reads::default()
        })
        .await?;
        Ok(accounts
            .into_iter()
            .map(|account| {
                named(&account)
                    .and_then(|number| held(number, &account))
                    .unwrap_or_else(|| Profile {
                        account,
                        ..Profile::default()
                    })
            })
            .collect())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        let caller = if own_view() {
            Caller::Own
        } else if let Some(app) = app_on_its_own_page() {
            Caller::App(app)
        } else {
            return Err(Error::new(
                "a live query is opened by the Profiles app's own view, or by an app's plugin for its own page",
            ));
        };
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        pcp::live::serve(&changed, || evaluate(&query, &caller, &reader)).await
    }

    async fn request_permission(&self, what: String, why: String) -> Result<()> {
        let Some(app) = app_on_its_own_page() else {
            return Err(Error::new(
                "a permission is asked for by an app's plugin, for its own page",
            ));
        };
        signed_in()?;
        if what != api::what::PROFILES {
            return Err(Error::new(format!(
                "{what} is nothing Profiles gives a permission for"
            )));
        }
        let why: String = why.trim().chars().take(api::MAX_WHY).collect();
        allowed(&app, &host::origin(), "", Some(&why)).await
    }

    async fn save(&self, profile: Option<Words>, provider: Option<String>) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        if profile.is_none() && provider.is_none() {
            return Err(Error::new("nothing was changed: there is nothing to save"));
        }
        if let Some(words) = &profile {
            if profiles_core::words_refused(&words.display_name, &words.bio).is_some() {
                return Err(Error::new(
                    "a display name is at most 50 characters, the words about yourself 300",
                ));
            }
        }
        if let Some(origin) = &provider {
            if !origin.is_empty() && !provider_form(origin) {
                return Err(Error::new("a provider is a node's address: https://, its host, nothing after (https://node.example)"));
            }
        }
        // ONE TRANSACTION for all of it: one press of Save is one thing to
        // sign, and to an account that acts through others' approval one
        // thing to approve.
        let mut transaction = host::transaction();
        if let Some(words) = &profile {
            // The service's `setProfile(display_name, bio)`.
            transaction.add(
                "setProfile",
                psio::to_pssz(&(words.display_name.clone(), words.bio.clone())),
            );
        }
        if let Some(origin) = &provider {
            // The service's `setProvider(origin)`.
            transaction.add("setProvider", psio::to_pssz(&(origin.clone(),)));
        }
        // It shows at once, as not yet confirmed; then as the chain says.
        let change = picture::begin(Change {
            words: profile,
            provider,
            picture: None,
        });
        let applied = match transaction.submit().await {
            Ok(applied) => applied,
            Err(error) => {
                picture::drop_change(change);
                return Err(error);
            }
        };
        // What is held of the user's own profile is what was just set, as
        // of the block the transaction was applied in: the plugin knows
        // what it said, and nothing is read again to learn of it. (The
        // service's event of it says the same, and changes nothing.)
        picture::confirm(change, &user, applied.block.clone());
        Ok(applied.id)
    }

    async fn set_picture(&self, image: Vec<u8>, content_type: String) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        put_picture(&user, image, content_type).await
    }

    async fn choose_picture(&self) -> Result<bool> {
        own_view_only()?;
        let user = signed_in()?;
        // THE HOST'S OWN CHOOSER: the user's choice is the host's to say,
        // and the file is read from the host by the number it gave.
        let picked = host::pick_files(host::PickOptions {
            title: api::CHOOSE_PICTURE_TITLE.to_string(),
            multiple: false,
            files: true,
            folders: false,
        })
        .await?;
        let Some(file) = picked.into_iter().next() else {
            return Ok(false);
        };
        // A file larger than any picture is not read at all.
        if file.size > MAX_PICTURE as u64 {
            return Err(Error::new(format!(
                "That file is {} KiB: a picture is at most 100 KiB.",
                file.size.div_ceil(1024)
            )));
        }
        let mut image = Vec::with_capacity(file.size as usize);
        while (image.len() as u64) < file.size {
            let more = (file.size - image.len() as u64).min(host::MAX_READ as u64) as u32;
            let part = host::read_file(file.handle, image.len() as u64, more).await?;
            if part.is_empty() {
                break;
            }
            image.extend_from_slice(&part);
        }
        // (What the host gave is held to what it said the file is.)
        image.truncate(file.size as usize);
        let Some(content_type) = profiles_core::picture_type(&image) else {
            return Err(Error::new(NOT_A_PICTURE));
        };
        put_picture(&user, image, content_type.to_string()).await?;
        Ok(true)
    }

    async fn remove_picture(&self) -> Result<String> {
        own_view_only()?;
        let user = signed_in()?;
        drop_picture(&user).await
    }

    async fn provider(&self, account: String) -> Result<String> {
        let sender = host::sender();
        if own_view() {
            return read_provider(&account).await;
        }
        if envelope::is_view(&sender) || sender == envelope::HOST {
            return Err(Error::new("a provider is asked for by an app's plugin"));
        }
        signed_in()?;
        allowed(&sender, &host::origin(), &account, None).await?;
        read_provider(&account).await
    }

    async fn revoke(&self, app: String) -> Result<()> {
        own_view_only()?;
        let app = app_key(&app);
        erase_permission(&app).await?;
        // Taken back on purpose: the app is asked about again the next
        // time it wants a profile.
        forget_question(&app).await
    }

    async fn grant(&self, app: String) -> Result<()> {
        own_view_only()?;
        let app = AccountNumber::from_exact(&app)
            .map_err(|_| Error::new(format!("{app} is not an app's name")))?
            .to_string();
        // The row is the permission, all of it: nobody else is told.
        let permission = Permission {
            app: app.clone(),
            what: api::what::PROFILES.to_string(),
            since: pcp::now_ms() / 1000,
        };
        // A no that was kept is over, and so is a request of it that
        // waited: one write with the permission.
        let waiting = decisions().await?.asked;
        let mut all = Batch::new().put(&permission).erase::<Declined>(&app);
        for row in waiting.iter().filter(|row| app_key(&row.app) == app) {
            all = all.erase::<Asked>(&row.id);
        }
        all.commit().await?;
        wrote(|held| {
            held.asked.retain(|r| app_key(&r.app) != app);
            held.declined.retain(|r| r.app != app);
            place(&mut held.granted, granted(&permission), |r| &r.app);
        });
        forget_question(&app).await
    }

    async fn ask_again(&self, app: String) -> Result<()> {
        own_view_only()?;
        let app = app_key(&app);
        erase_declined(&app).await?;
        forget_question(&app).await
    }

    async fn answer_request(&self, id: String, allow: bool) -> Result<()> {
        // The decision is the user's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        own_view_only()?;
        let Some(row) = Table::<Asked>::new().get(&id).await? else {
            return Err(Error::new("that request is not waiting any more"));
        };
        // THE DECISION IS ONE WRITE: the request is done and the answer is
        // on record together, and every open query says both at once.
        // (The answer is kept under the app's key, the request named the
        // app as the broker did.)
        let app = app_key(&row.app);
        let since = pcp::now_ms() / 1000;
        let done = Batch::new().erase::<Asked>(&id);
        if allow {
            let permission = Permission {
                app: app.clone(),
                what: row.what.clone(),
                since,
            };
            done.put(&permission)
                .erase::<Declined>(&app)
                .commit()
                .await?;
            wrote(|held| {
                held.asked.retain(|r| r.id != id);
                held.declined.retain(|r| r.app != app);
                place(&mut held.granted, granted(&permission), |r| &r.app);
            });
        } else {
            // Refused: kept, as a permission is. The app is not asked
            // about again until the user says so in Profiles' own view.
            let no = Declined {
                app: app.clone(),
                what: row.what.clone(),
                since,
            };
            done.put(&no).commit().await?;
            wrote(|held| {
                held.asked.retain(|r| r.id != id);
                place(&mut held.declined, refused(&no), |r| &r.app);
            });
        }
        forget_question(&app).await?;
        // Done: the client goes back to where the user was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }
}

/// One answer of a live query: the query run over what is held, after
/// what it selects and is not held was read. A query that was just opened
/// while the service's events are not followed reads all it selects.
async fn evaluate(query: &[u8], caller: &Caller, reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    let mut decided = None;
    // (Each round reads what the round before noted; a query selects a
    // fixed set of rows, so the second round has all of it. The bound is
    // for a row that goes stale while another is read.)
    for _ in 0..4 {
        let root = query::Root::new(caller.clone(), user.clone(), decided.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let reads = root.reads.take();
        if root.needs_decisions.get() && decided.is_none() {
            decided = Some(decisions().await?);
            continue;
        }
        if reader.just_opened() && !picture::following() {
            picture::stale(&reads);
        }
        if !picture::to_read(&reads).is_empty() {
            // (What was read is also another open query's to say.)
            if picture::ensure(&reads).await? {
                picture::announce();
            }
            continue;
        }
        let block = picture::as_of(&reads);
        reader.selected(reads);
        return Ok(Live {
            block,
            pending: root.pending.get(),
            followed: picture::followed(),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag],
    tables: [Permission, Asked, Declined, Raised],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Profiles, &m.method, &m.body).await
    },
}
