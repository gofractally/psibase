//! The contacts app's client plugin: `contacts`'s `/client/client-plugin.wasm`.
//!
//! WHERE THE LIST LIVES. In the persistent table `Contact`, kept by the
//! host for this device and this user (the host keys what it keeps by
//! network, user and app). Nothing of it is on the chain, and no other
//! app's plugin can read the table. The plugin holds a copy in linear
//! memory, ordered for showing (`Listed`) and by nickname (`Nick`), which
//! it reads from the persistent table once after it starts; every change
//! is written to the persistent table first.
//!
//! WHAT IT ASKS OF OTHERS.
//! - Its own service, by query through the host: whether an account
//!   exists ([`known`]). A client plugin can query no other service.
//! - Profiles' client plugin, through the broker: PEOPLE ARE SHOWN THROUGH
//!   PROFILES (display name, picture, the few words an account says of
//!   itself), unless the user turned that off (`show_profiles`). Asked a
//!   list at a time (`profiles`: one call for the accounts a page shows),
//!   and never while a list is being answered: the list is answered from
//!   what is held, the profiles are read afterwards and the views are
//!   told when something came. Whether Contacts may read is Profiles' to
//!   decide and to ask the user (once; a no is kept there): once it said
//!   no, it is left alone until the user says "Show them" again.
//!
//! WHAT OTHER APPS GET. One contact the user picks (`pick`), the account
//! a name stands for (`resolve`, once the user allowed that app), or the
//! word that an account they suggested is a contact now (`suggest`: the
//! user adds it here, in this app's own view, or does not).
//! See the head of the interface (`api`).

pub use contacts_client_api as api;

pub mod live;
mod text;

use api::{
    events, problem, what, ApiHandler, Asking, Contact, Granted, Imported, Outcome, Skipped, Status,
};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, table, Batch, Connection, Edge, Error, Notify, Page,
    PageInfo, Remote, Result, Signal, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// A contact. Kept by the host: it outlives the program, and no other
/// app's plugin can read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub account: String,
    pub nickname: String,
    pub note: String,
    pub added_at: u64,
}
table!(Kept as "Contact", persistent, String, |row| row.account.clone());

/// The same, in memory, in the order the list is shown in: by the name
/// shown (the nickname in lower case, or the account where there is
/// none), then by account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Listed {
    pub sort: String,
    pub contact: Kept,
}
table!(Listed, transient, (String, String), |row| (
    row.sort.clone(),
    row.contact.account.clone()
));

/// Whose a nickname is (in lower case): a nickname is one contact's.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Nick {
    pub nick: String,
    pub account: String,
}
table!(Nick, transient, String, |row| row.nick.clone());

/// What Profiles said of an account, and when (ms).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Seen {
    pub account: String,
    pub display_name: String,
    pub avatar: String,
    pub read_at: u64,
    pub bio: String,
}
table!(Seen as "Profile", transient, String, |row| row.account.clone());

/// A choice of the user's that is kept on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Setting {
    pub name: String,
    pub on: bool,
}
table!(Setting, persistent, String, |row| row.name.clone());

/// The setting: names and pictures are read from Profiles.
const SHOW_PROFILES: &str = "show-profiles";

/// An app the user let ask which account a name stands for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permission {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Permission, persistent, String, |row| row.app.clone());

/// A request of another app that waits for the user. Kept by the host, so
/// that it is still there if the program (or a browser's page) is not the
/// same when the user decides.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Asked {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub what: String,
    pub text: String,
    pub asked_at: u64,
}
table!(Asked, persistent, String, |row| row.id.clone());

/// What the user chose for an app's `pick`, until that app takes it: one
/// for an app. Kept by the host for the same reason as `Asked`: where the
/// user decides on another page, the app asks again afterwards.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Chosen {
    pub app: String,
    /// Empty: the user chose none.
    pub account: String,
    /// When (ms).
    pub chosen_at: u64,
}
table!(Chosen, persistent, String, |row| row.app.clone());

/// What the user answered to an app's `suggest`, until that app takes it:
/// one for an app, kept as `Chosen` is and for as long.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Suggested {
    pub app: String,
    pub account: String,
    /// It is one of the user's contacts (added then, or there already).
    pub added: bool,
    /// When (ms).
    pub answered_at: u64,
}
table!(Suggested, persistent, String, |row| row.app.clone());

/// For how long a choice waits for the app that asked. After that it is
/// nothing: an app does not get, tomorrow, what the user chose today.
const CHOICE_GOOD_MS: u64 = 10 * 60_000;

/// After how long a profile is asked for again.
const PROFILE_FRESH_MS: u64 = 60_000;

/// How many accounts one query asks about.
const KNOWN_AT_ONCE: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    New,
    Loading,
    Loaded,
}

#[derive(Default)]
struct State {
    phase: Phase,
    /// The setting `SHOW_PROFILES`, as last read or written.
    profiles_on: bool,
    /// Profiles did not let Contacts read (or could not be asked): it is
    /// not asked again until the user says so or the plugin starts again.
    profiles_refused: bool,
    /// Profiles has answered Contacts since the plugin started: reading is
    /// allowed, and one contact looked up alone may be asked about too.
    profiles_answered: bool,
    /// The accounts whose profile is wanted; a task reads them while any are.
    wanted: BTreeSet<String>,
    reading: bool,
    /// Apps the user refused `resolve`, until this instance ends.
    refused: BTreeSet<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static LOADED: Signal = Signal::new();
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

pub struct Contacts;

/// Tells the views that listen, and the open live queries: whatever is
/// said here changed something a query may select (the list, a request, a
/// permission, a setting, what is held of a contact's profile).
fn emit() -> events::api::Proxy<Notify> {
    live::changed();
    events::api::Proxy(Notify::views())
}

fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

/// The app's own view, with somebody signed in: whose list it is.
fn mine() -> Result<String> {
    if !own_view() {
        return Err(Error::new("this is for the Contacts app's own view"));
    }
    signed_in()
}

/// Another app's plugin, by the broker's word for who is calling.
fn other_app() -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender) || sender == envelope::HOST || sender == host::service() {
        return Err(Error::new("this is asked by another app's plugin"));
    }
    signed_in()?;
    Ok(sender)
}

fn sort_of(row: &Kept) -> String {
    if row.nickname.is_empty() {
        row.account.clone()
    } else {
        row.nickname.to_lowercase()
    }
}

fn listed(row: &Kept) -> Listed {
    Listed {
        sort: sort_of(row),
        contact: row.clone(),
    }
}

/// Reads the persistent table into memory, once. Every method that looks
/// at the list awaits this first.
async fn loaded() -> Result<()> {
    loop {
        match state(|s| s.phase) {
            Phase::Loaded => return Ok(()),
            Phase::Loading => LOADED.with(Signal::clone).wait().await,
            Phase::New => break,
        }
    }
    state(|s| s.phase = Phase::Loading);
    let result = load().await;
    state(|s| {
        s.phase = if result.is_ok() {
            Phase::Loaded
        } else {
            Phase::New
        }
    });
    LOADED.with(|signal| signal.notify_all());
    result
}

async fn load() -> Result<()> {
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let rows = Table::<Kept>::new().range(page).await?;
        for row in rows.nodes() {
            Table::<Listed>::new().put(&listed(row)).await?;
            if !row.nickname.is_empty() {
                Table::<Nick>::new()
                    .put(&Nick {
                        nick: row.nickname.to_lowercase(),
                        account: row.account.clone(),
                    })
                    .await?;
            }
        }
        if !rows.page_info.has_next_page {
            break;
        }
        page = Page::after(pcp::page::MAX_PAGE, rows.page_info.end_cursor.clone());
    }
    // PEOPLE ARE SHOWN THROUGH PROFILES unless the user turned that off
    // here (2026-12-10; until then it was off until turned on). Whether
    // Contacts may read is Profiles' to decide, and the user's there.
    let on = Table::<Setting>::new()
        .get(&SHOW_PROFILES.to_string())
        .await?
        .map_or(true, |s| s.on);
    state(|s| s.profiles_on = on);
    // A choice nobody came for is nothing.
    let now = pcp::now_ms();
    let chosen = Table::<Chosen>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?;
    for row in chosen
        .nodes()
        .filter(|row| now.saturating_sub(row.chosen_at) > CHOICE_GOOD_MS)
    {
        Table::<Chosen>::new().erase_if(&row.app, row).await?;
    }
    let suggested = Table::<Suggested>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?;
    for row in suggested
        .nodes()
        .filter(|row| now.saturating_sub(row.answered_at) > CHOICE_GOOD_MS)
    {
        Table::<Suggested>::new().erase_if(&row.app, row).await?;
    }
    Ok(())
}

/// Which of `names` (account names, well formed) are accounts of this
/// network: asked of the app's own service, the only one a client plugin
/// can query.
async fn known(names: &BTreeSet<String>) -> Result<BTreeMap<String, bool>> {
    #[derive(Deserialize)]
    struct Answer {
        data: Option<BTreeMap<String, bool>>,
        errors: Option<serde_json::Value>,
    }
    let names: Vec<&String> = names.iter().collect();
    let mut all = BTreeMap::new();
    for some in names.chunks(KNOWN_AT_ONCE) {
        let fields: String = some
            .iter()
            .enumerate()
            .map(|(i, name)| format!(r#" a{i}: exists(account: "{name}")"#))
            .collect();
        let answer = host::query(format!("query {{{fields} }}")).await?;
        let answer: Answer = serde_json::from_str(&answer)
            .map_err(|e| Error::new(format!("the contacts service's answer: {e}")))?;
        let Some(data) = answer.data else {
            return Err(Error::of(
                kind::REFUSED,
                format!(
                    "the contacts service refused the query: {}",
                    answer.errors.unwrap_or_default()
                ),
            ));
        };
        for (i, name) in some.iter().enumerate() {
            let Some(exists) = data.get(&format!("a{i}")) else {
                return Err(Error::new(
                    "the contacts service's answer leaves an account out",
                ));
            };
            all.insert((*name).clone(), *exists);
        }
    }
    Ok(all)
}

fn account_name(text: &str) -> Option<String> {
    let name = text.trim().to_lowercase();
    AccountNumber::from_exact(&name).ok().map(|_| name)
}

fn trouble(problem: &str, text: impl Into<String>) -> Outcome {
    Outcome {
        problem: problem.to_string(),
        text: text.into(),
    }
}

/// What was typed for a contact, made ready: the account's name as an
/// account is named, the nickname and the note without spaces around them.
/// Nothing is asked of anybody here.
fn clean(account: &str, nickname: &str, note: &str) -> core::result::Result<Kept, Outcome> {
    let Some(name) = account_name(account) else {
        return Err(trouble(
            problem::NOT_AN_ACCOUNT_NAME,
            format!("“{}” is not a name an account can have.", account.trim()),
        ));
    };
    let mut nickname = nickname.trim().to_string();
    let note = note.trim().to_string();
    if nickname.chars().count() > api::MAX_NICKNAME {
        return Err(trouble(
            problem::TOO_LONG,
            format!("A nickname is at most {} characters.", api::MAX_NICKNAME),
        ));
    }
    if nickname.chars().any(char::is_control) {
        return Err(trouble(problem::TOO_LONG, "A nickname is one line."));
    }
    if note.chars().count() > api::MAX_NOTE {
        return Err(trouble(
            problem::TOO_LONG,
            format!("A note is at most {} characters.", api::MAX_NOTE),
        ));
    }
    // An account's own name as its nickname says nothing.
    if nickname.to_lowercase() == name {
        nickname.clear();
    }
    Ok(Kept {
        account: name,
        nickname,
        note,
        added_at: 0,
    })
}

/// The names `known` must be asked about before `row` can be placed: the
/// account itself (when it is new) and its nickname, if that could be
/// another account's name.
fn to_ask(row: &Kept, new: bool, names: &mut BTreeSet<String>) {
    if new {
        names.insert(row.account.clone());
    }
    if let Some(name) = account_name(&row.nickname) {
        names.insert(name);
    }
}

/// Puts `row` in the list (`add`: it must be new; else it must be there,
/// and keeps when it was added). Everything that can be wrong with it is
/// said in the outcome; nothing was changed then.
async fn place(mut row: Kept, add: bool, exist: &BTreeMap<String, bool>) -> Result<Outcome> {
    let table = Table::<Kept>::new();
    let before = table.get(&row.account).await?;
    match (&before, add) {
        (Some(_), true) => {
            return Ok(trouble(
                problem::ALREADY_A_CONTACT,
                format!("{} is in your contacts already.", row.account),
            ))
        }
        (None, false) => {
            return Ok(trouble(
                problem::NOT_A_CONTACT,
                format!("{} is not in your contacts.", row.account),
            ))
        }
        _ => {}
    }
    if let Some(before) = &before {
        row.added_at = before.added_at;
    } else {
        if exist.get(&row.account) != Some(&true) {
            return Ok(trouble(
                problem::NO_SUCH_ACCOUNT,
                format!("There is no account named {} on this network.", row.account),
            ));
        }
        if Table::<Listed>::new().len() >= api::MAX_CONTACTS {
            return Ok(trouble(
                problem::LIST_FULL,
                format!(
                    "Your list holds {} contacts, and that is the most.",
                    api::MAX_CONTACTS
                ),
            ));
        }
        if row.added_at == 0 {
            row.added_at = pcp::now_ms() / 1000;
        }
    }
    let nick = row.nickname.to_lowercase();
    // The nickname may not be ANOTHER account's name: of a contact, or of
    // an account on the network.
    if let Some(name) = account_name(&row.nickname) {
        if table.get(&name).await?.is_some() || exist.get(&name) == Some(&true) {
            return Ok(trouble(
                problem::NICKNAME_IS_AN_ACCOUNT,
                format!("“{}” is the name of another account. Choose a nickname that is not an account's name.", row.nickname),
            ));
        }
    }
    // From here to the write nothing is awaited that another task could
    // run in (a table in memory answers at once): the nickname is checked
    // and taken in one step, and given back if the write does not happen.
    let nicks = Table::<Nick>::new();
    if !nick.is_empty() {
        if let Some(taken) = nicks
            .get(&nick)
            .await?
            .filter(|taken| taken.account != row.account)
        {
            return Ok(trouble(
                problem::NICKNAME_TAKEN,
                format!(
                    "You already call {} “{}”. A nickname is one contact's.",
                    taken.account, row.nickname
                ),
            ));
        }
    }
    if let Some(taken) = nicks
        .get(&row.account)
        .await?
        .filter(|taken| taken.account != row.account)
    {
        return Ok(trouble(
            problem::NICKNAME_TAKEN,
            format!(
                "You call {} “{}”, which is this account's name. Change that nickname first.",
                taken.account, row.account
            ),
        ));
    }
    let old_nick = before
        .as_ref()
        .map(|b| b.nickname.to_lowercase())
        .unwrap_or_default();
    if !nick.is_empty() {
        nicks
            .put(&Nick {
                nick: nick.clone(),
                account: row.account.clone(),
            })
            .await?;
    }
    let written = table.put_if(&row, before.as_ref()).await;
    if !matches!(written, Ok(true)) {
        // Not written: the nickname is given back.
        if !nick.is_empty() && nick != old_nick {
            nicks.erase(&nick).await?;
        }
        written?;
        return Err(Error::new("the contact was changed meanwhile: try again"));
    }
    if !old_nick.is_empty() && old_nick != nick {
        nicks.erase(&old_nick).await?;
    }
    let shown = Table::<Listed>::new();
    if let Some(before) = &before {
        shown
            .erase(&(sort_of(before), before.account.clone()))
            .await?;
    }
    shown.put(&listed(&row)).await?;
    Ok(Outcome::default())
}

fn profiles() -> profiles_client_api::api::Proxy<Remote> {
    profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
}

/// A contact as a view shows it: with what is held of its profile, unless
/// the user turned that off. Nothing is awaited from anybody.
async fn shown(row: Kept) -> Result<Contact> {
    let mut contact = Contact {
        account: row.account,
        nickname: row.nickname,
        note: row.note,
        added_at: row.added_at,
        ..Contact::default()
    };
    if state(|s| s.profiles_on) {
        if let Some(seen) = Table::<Seen>::new().get(&contact.account).await? {
            contact.display_name = seen.display_name;
            contact.avatar = seen.avatar;
            contact.bio = seen.bio;
        }
    }
    Ok(contact)
}

async fn shown_page(rows: Connection<Kept>) -> Result<Connection<Contact>> {
    let mut edges = Vec::with_capacity(rows.edges.len());
    for edge in rows.edges {
        edges.push(Edge {
            node: shown(edge.node).await?,
            cursor: edge.cursor,
        });
    }
    want_profiles(edges.iter().map(|edge| edge.node.account.clone()).collect()).await?;
    Ok(Connection {
        edges,
        page_info: rows.page_info,
        block: 0,
    })
}

/// The profiles of these accounts are wanted: they are read AFTER the
/// caller has its answer, by a task of the plugin's own, and the views are
/// told if something came. Nothing is read once the user turned names
/// and pictures off, and nothing more once Profiles said no.
async fn want_profiles(accounts: Vec<String>) -> Result<()> {
    if !state(|s| s.profiles_on && !s.profiles_refused) {
        return Ok(());
    }
    let now = pcp::now_ms();
    for account in accounts {
        let fresh = Table::<Seen>::new()
            .get(&account)
            .await?
            .is_some_and(|seen| now.saturating_sub(seen.read_at) < PROFILE_FRESH_MS);
        if !fresh {
            state(|s| s.wanted.insert(account));
        }
    }
    if state(|s| !s.wanted.is_empty() && !std::mem::replace(&mut s.reading, true)) {
        pcp::spawn(async {
            let result = read_profiles().await;
            state(|s| s.reading = false);
            result
        });
    }
    Ok(())
}

/// What Profiles said of an account, into `Seen`. True: what is held of
/// it changed.
async fn keep_profile(profile: profiles_client_api::Profile) -> Result<bool> {
    let table = Table::<Seen>::new();
    let before = table.get(&profile.account).await?;
    let changed = before.map_or(true, |b| {
        b.display_name != profile.display_name || b.avatar != profile.avatar || b.bio != profile.bio
    });
    table
        .put(&Seen {
            account: profile.account,
            display_name: profile.display_name,
            avatar: profile.avatar,
            bio: profile.bio,
            read_at: pcp::now_ms(),
        })
        .await?;
    Ok(changed)
}

/// One account's profile from Profiles' plugin, into `Seen`. True: what
/// is held of it changed.
async fn read_profile(account: &str) -> Result<bool> {
    let profile = profiles().profile(account.to_string()).await?;
    keep_profile(profile.unwrap_or_else(|| profiles_client_api::Profile {
        account: account.to_string(),
        ..Default::default()
    }))
    .await
}

/// The wanted profiles, read from Profiles' plugin A LIST AT A TIME
/// (`profiles`: one call, and one decision of Profiles', for every account
/// a page shows; never one call for each row).
async fn read_profiles() -> Result<()> {
    let mut changed = false;
    loop {
        let batch: Vec<String> = state(|s| {
            let mut batch = Vec::new();
            while batch.len() < profiles_client_api::MAX_PROFILES {
                match s.wanted.pop_first() {
                    Some(account) => batch.push(account),
                    None => break,
                }
            }
            batch
        });
        if batch.is_empty() {
            break;
        }
        match profiles().profiles(batch).await {
            Ok(read) => {
                state(|s| s.profiles_answered = true);
                for profile in read {
                    changed |= keep_profile(profile).await?;
                }
            }
            Err(error) => {
                // Profiles said no (the user decides that there), or it
                // cannot be asked now: the list stays as it is, with
                // plain account names, and Profiles is left alone.
                pcp::log(&format!("contacts: profiles are not read: {error}"));
                state(|s| {
                    s.wanted.clear();
                    s.profiles_refused = true;
                });
                changed = true;
                break;
            }
        }
    }
    if changed {
        emit().contacts_changed();
    }
    Ok(())
}

/// A contact as the list has it, by its account (as a caller gave it),
/// with what is already held of its profile; none: it is not a contact.
/// Nothing is asked of Profiles, and nothing of the node.
pub(crate) async fn kept_contact(account: &str) -> Result<Option<Contact>> {
    loaded().await?;
    let Some(name) = account_name(account) else {
        return Ok(None);
    };
    match Table::<Kept>::new().get(&name).await? {
        Some(row) => Ok(Some(shown(row).await?)),
        None => Ok(None),
    }
}

fn asking(row: Asked) -> Asking {
    Asking {
        id: row.id,
        app: row.app,
        origin: row.origin,
        what: row.what,
        text: row.text,
        asked_at: row.asked_at,
    }
}

/// Writes down that `app` asks for `what` (once for an app and a thing,
/// however often it asks before the user decided), has the client bring
/// Contacts' view to the front for it, and gives the refusal the caller is
/// answered with at once: the user has to decide first. Nothing waits here.
async fn ask_user(app: &str, what: &str, text: &str, sentence: &str) -> Result<Error> {
    let waiting = Table::<Asked>::new()
        .range(Page::first(pcp::page::MAX_PAGE))
        .await?;
    let before = waiting
        .nodes()
        .find(|row| row.app == app && row.what == what);
    // (A suggestion is of ONE account: an app that suggests another while
    // the first waits has the first taken back. One waits for an app.)
    if let Some(row) = before.filter(|row| what == what::ADD && row.text != text) {
        Table::<Asked>::new().erase(&row.id).await?;
    }
    let id = match before.filter(|row| what != what::ADD || row.text == text) {
        Some(row) => row.id.clone(),
        None => {
            let id = format!("{app}-{what}-{}", pcp::now_ms());
            Table::<Asked>::new()
                .put(&Asked {
                    id: id.clone(),
                    app: app.to_string(),
                    origin: host::origin(),
                    what: what.to_string(),
                    text: text.to_string(),
                    asked_at: pcp::now_ms() / 1000,
                })
                .await?;
            emit().requests_changed();
            id
        }
    };
    // Shown now, or not (nobody is there; a client that cannot switch
    // views now): the request is on record either way. Awaited BEFORE the
    // caller is refused, so that the refusal is sent knowing which.
    let _ = host::present(what, id.clone()).await;
    let service = host::service();
    Ok(Error::needs_user(
        &service,
        &id,
        format!("{sentence}, in {service}"),
    ))
}

/// The account `text` stands for, in the user's list or on the network.
async fn resolve_text(text: &str) -> Result<Option<String>> {
    loaded().await?;
    let name = account_name(text);
    if let Some(name) = &name {
        if Table::<Kept>::new().get(name).await?.is_some() {
            return Ok(Some(name.clone()));
        }
    }
    if let Some(nick) = Table::<Nick>::new()
        .get(&text.trim().to_lowercase())
        .await?
    {
        return Ok(Some(nick.account));
    }
    let Some(name) = name else { return Ok(None) };
    let exist = known(&BTreeSet::from([name.clone()])).await?;
    Ok((exist.get(&name) == Some(&true)).then_some(name))
}

/// The invite app's plugin's one method this one calls, declared here so
/// that this crate does not link the invite app's.
mod invite_app {
    use psibase_client_plugin::interface;
    pub const INVITE: &str = "invite";
    interface! {
        pub trait Invite = "invite" {
            fn made_me(id: u32) -> bool;
        }
    }
}

impl ApiHandler for Contacts {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: every open query is answered for who is signed in.
        live::changed();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<pcp::live::Live> {
        live::serve(query).await
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        if !pcp::card::for_this_caller() {
            return Err(Error::new("a card is for the landing page"));
        }
        let mut card = pcp::card::Card {
            title: "Contacts".to_string(),
            ..Default::default()
        };
        if host::user().is_empty() {
            card.lines.push("Sign in to see your contacts".to_string());
            return Ok(card);
        }
        loaded().await?;
        card.lines.push(match Table::<Listed>::new().len() {
            0 => "No contacts yet".to_string(),
            1 => "1 contact, kept on this device".to_string(),
            n => format!("{n} contacts, kept on this device"),
        });
        let waiting = Table::<Asked>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .edges
            .len();
        if waiting > 0 {
            card.notice = format!("{waiting} waiting for you to decide");
        }
        Ok(card)
    }

    async fn pick(&self) -> Result<String> {
        let app = other_app()?;
        // What the user chose for this app, if they did: taken once.
        let chosen = Table::<Chosen>::new();
        if let Some(choice) = chosen.get(&app).await? {
            if chosen.erase_if(&app, &choice).await?
                && pcp::now_ms().saturating_sub(choice.chosen_at) <= CHOICE_GOOD_MS
            {
                if choice.account.is_empty() {
                    return Err(Error::of(kind::DECLINED, "you chose no contact"));
                }
                return Ok(choice.account);
            }
        }
        Err(ask_user(
            &app,
            what::PICK,
            "",
            &format!("choose the contact {app} gets"),
        )
        .await?)
    }

    async fn resolve(&self, text: String) -> Result<Option<String>> {
        if own_view() {
            signed_in()?;
            return resolve_text(&text).await;
        }
        let app = other_app()?;
        if Table::<Permission>::new().get(&app).await?.is_none() {
            if state(|s| s.refused.contains(&app)) {
                return Err(Error::of(
                    kind::DECLINED,
                    format!("you did not let {app} look up your contacts' names"),
                ));
            }
            return Err(ask_user(
                &app,
                what::RESOLVE,
                text.trim(),
                &format!("whether {app} may look up names in your contacts is yours to decide"),
            )
            .await?);
        }
        resolve_text(&text).await
    }

    async fn resolve_allowed(&self) -> Result<bool> {
        let app = other_app()?;
        Ok(Table::<Permission>::new().get(&app).await?.is_some())
    }

    async fn suggest(&self, account: String, nickname: String, back: String) -> Result<bool> {
        let app = other_app()?;
        let Some(name) = account_name(&account) else {
            return Err(Error::new("that is not a name an account can have"));
        };
        // What the user answered for this app, if they did: taken once,
        // and only as the answer about the account it was about.
        let answered = Table::<Suggested>::new();
        if let Some(answer) = answered.get(&app).await? {
            if answered.erase_if(&app, &answer).await?
                && answer.account == name
                && pcp::now_ms().saturating_sub(answer.answered_at) <= CHOICE_GOOD_MS
            {
                if answer.added {
                    return Ok(true);
                }
                return Err(Error::of(
                    kind::DECLINED,
                    format!("you did not add {name} to your contacts"),
                ));
            }
        }
        // The nickname is an offer: one line, cut to what a nickname may be.
        let nickname: String = nickname
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(api::MAX_NICKNAME)
            .collect();
        let back = if suggestion_back(&back) {
            back
        } else {
            String::new()
        };
        Err(ask_user(
            &app,
            what::ADD,
            &format!("{name}\n{nickname}\n{back}"),
            &format!("adding {name} to your contacts is yours to decide"),
        )
        .await?)
    }

    async fn contacts(&self, page: Page) -> Result<Connection<Contact>> {
        mine()?;
        loaded().await?;
        shown_page(
            Table::<Listed>::new()
                .range(page)
                .await?
                .map(|row| row.contact),
        )
        .await
    }

    async fn find(&self, prefix: String, page: Page) -> Result<Connection<Contact>> {
        mine()?;
        loaded().await?;
        let (size, forward) = page.size()?;
        if !forward {
            return Err(Error::new(
                "what is found is paged from the front: `first` (+ `after`)",
            ));
        }
        let prefix = prefix.trim().to_lowercase();
        // The nicknames, in their order, from where the page begins. The
        // list is in memory and bounded: it is walked, not searched on the
        // node.
        let mut found: Vec<Edge<Kept>> = Vec::new();
        let mut walk = Page {
            first: Some(pcp::page::MAX_PAGE),
            after: page.after.clone(),
            ..Page::default()
        };
        let mut more = false;
        'walk: loop {
            let nicks = Table::<Nick>::new().range(walk).await?;
            for edge in &nicks.edges {
                if !edge.node.nick.starts_with(&prefix) {
                    continue;
                }
                if found.len() == size {
                    more = true;
                    break 'walk;
                }
                if let Some(row) = Table::<Listed>::new()
                    .get(&(edge.node.nick.clone(), edge.node.account.clone()))
                    .await?
                {
                    found.push(Edge {
                        node: row.contact,
                        cursor: edge.cursor.clone(),
                    });
                }
            }
            if !nicks.page_info.has_next_page {
                break;
            }
            walk = Page::after(pcp::page::MAX_PAGE, nicks.page_info.end_cursor.clone());
        }
        let page_info = PageInfo {
            has_next_page: more,
            has_previous_page: page
                .after
                .as_deref()
                .is_some_and(|cursor| !cursor.is_empty()),
            start_cursor: found.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: found.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        };
        shown_page(Connection {
            edges: found,
            page_info,
            block: 0,
        })
        .await
    }

    async fn contact(&self, account: String) -> Result<Option<Contact>> {
        mine()?;
        loaded().await?;
        let Some(name) = account_name(&account) else {
            return Ok(None);
        };
        let Some(row) = Table::<Kept>::new().get(&name).await? else {
            return Ok(None);
        };
        let contact = shown(row).await?;
        // ONE CONTACT LOOKED UP ALONE RAISES NO QUESTION: Profiles is asked
        // for it only once Profiles has answered a list (so a page that
        // looks one account up, as the welcome's does, never has Profiles'
        // question come up over it). The list's own read is what asks.
        if state(|s| s.profiles_answered) {
            want_profiles(vec![contact.account.clone()]).await?;
        }
        Ok(Some(contact))
    }

    async fn add(&self, account: String, nickname: String, note: String) -> Result<Outcome> {
        mine()?;
        loaded().await?;
        let row = match clean(&account, &nickname, &note) {
            Ok(row) => row,
            Err(outcome) => return Ok(outcome),
        };
        let mut names = BTreeSet::new();
        to_ask(&row, true, &mut names);
        let exist = known(&names).await?;
        let outcome = place(row, true, &exist).await?;
        if outcome.done() {
            emit().contacts_changed();
        }
        Ok(outcome)
    }

    async fn edit(&self, account: String, nickname: String, note: String) -> Result<Outcome> {
        mine()?;
        loaded().await?;
        let row = match clean(&account, &nickname, &note) {
            Ok(row) => row,
            Err(outcome) => return Ok(outcome),
        };
        let mut names = BTreeSet::new();
        to_ask(&row, false, &mut names);
        let exist = known(&names).await?;
        let outcome = place(row, false, &exist).await?;
        if outcome.done() {
            emit().contacts_changed();
        }
        Ok(outcome)
    }

    async fn remove(&self, account: String) -> Result<Outcome> {
        mine()?;
        loaded().await?;
        let table = Table::<Kept>::new();
        let before = match account_name(&account) {
            Some(name) => table.get(&name).await?,
            None => None,
        };
        let Some(before) = before else {
            return Ok(trouble(
                problem::NOT_A_CONTACT,
                format!("{} is not in your contacts.", account.trim()),
            ));
        };
        if !table.erase_if(&before.account, &before).await? {
            return Err(Error::new("the contact was changed meanwhile: try again"));
        }
        Table::<Listed>::new()
            .erase(&(sort_of(&before), before.account.clone()))
            .await?;
        if !before.nickname.is_empty() {
            Table::<Nick>::new()
                .erase(&before.nickname.to_lowercase())
                .await?;
        }
        emit().contacts_changed();
        Ok(Outcome::default())
    }

    async fn export_list(&self) -> Result<String> {
        mine()?;
        loaded().await?;
        let mut rows = Vec::new();
        let mut page = Page::first(pcp::page::MAX_PAGE);
        loop {
            let some = Table::<Listed>::new().range(page).await?;
            rows.extend(some.nodes().map(|row| row.contact.clone()));
            if !some.page_info.has_next_page {
                break;
            }
            page = Page::after(pcp::page::MAX_PAGE, some.page_info.end_cursor.clone());
        }
        Ok(text::write(&rows))
    }

    async fn import_list(&self, text: String, replace: bool) -> Result<Imported> {
        mine()?;
        loaded().await?;
        let mut imported = Imported::default();
        if text.len() > api::MAX_IMPORT {
            imported.problem = problem::NOT_A_LIST.to_string();
            imported.text = format!(
                "That is more than {} KB: too much for a list of contacts.",
                api::MAX_IMPORT / 1024
            );
            return Ok(imported);
        }
        let entries = match text::read(&text) {
            Ok(entries) => entries,
            Err(why) => {
                imported.problem = problem::NOT_A_LIST.to_string();
                imported.text = why;
                return Ok(imported);
            }
        };
        // What can be told without asking; then ONE round of questions to
        // the service for all of them.
        let mut rows = Vec::new();
        let mut names = BTreeSet::new();
        for entry in entries {
            match clean(&entry.account, &entry.nickname, &entry.note) {
                Ok(mut row) => {
                    row.added_at = entry.added_at.min(pcp::now_ms() / 1000);
                    to_ask(&row, true, &mut names);
                    rows.push(row);
                }
                Err(outcome) => imported.skipped.push(Skipped {
                    account: entry.account.trim().to_string(),
                    problem: outcome.problem,
                    text: outcome.text,
                }),
            }
        }
        let exist = known(&names).await?;
        for row in rows {
            let account = row.account.clone();
            let there = Table::<Kept>::new().get(&account).await?.is_some();
            if there && !replace {
                imported.kept += 1;
                continue;
            }
            let outcome = place(row, !there, &exist).await?;
            if !outcome.done() {
                imported.skipped.push(Skipped {
                    account,
                    problem: outcome.problem,
                    text: outcome.text,
                });
            } else if there {
                imported.changed += 1;
            } else {
                imported.added += 1;
            }
        }
        if imported.added + imported.changed > 0 {
            emit().contacts_changed();
        }
        Ok(imported)
    }

    async fn made_by_invite(&self, id: u32) -> Result<bool> {
        if !own_view() {
            return Err(Error::new("this is for the Contacts app's own view"));
        }
        // The invite app's word, about who is signed in: nothing is asked of the node from here.
        invite_app::invite::Proxy(psibase_client_plugin::Remote::new(invite_app::INVITE))
            .made_me(id)
            .await
    }

    async fn status(&self) -> Result<Status> {
        mine()?;
        loaded().await?;
        let waiting = Table::<Asked>::new()
            .range(Page::first(pcp::page::MAX_PAGE))
            .await?
            .edges
            .len() as u32;
        Ok(state(|s| Status {
            contacts: Table::<Listed>::new().len() as u32,
            profiles_on: s.profiles_on,
            profiles_refused: s.profiles_on && s.profiles_refused,
            waiting,
        }))
    }

    async fn show_profiles(&self, on: bool) -> Result<bool> {
        let user = mine()?;
        loaded().await?;
        Table::<Setting>::new()
            .put(&Setting {
                name: SHOW_PROFILES.to_string(),
                on,
            })
            .await?;
        state(|s| {
            s.profiles_on = on;
            s.profiles_refused = false;
            s.wanted.clear();
        });
        if !on {
            emit().contacts_changed();
            return Ok(false);
        }
        // Asked now, of Profiles, for the user's own profile: Profiles
        // decides whether Contacts may read, and asks the user in its own
        // view if it has no answer yet. Its refusal is the view's to take,
        // with its kind (`needs-user`: the user decides in Profiles).
        match read_profile(&user).await {
            Ok(_) => {
                state(|s| s.profiles_answered = true);
                emit().contacts_changed();
                Ok(true)
            }
            Err(error) => {
                state(|s| s.profiles_refused = true);
                emit().contacts_changed();
                Err(error)
            }
        }
    }

    async fn permissions(&self, page: Page) -> Result<Connection<Granted>> {
        mine()?;
        Ok(Table::<Permission>::new()
            .range(page)
            .await?
            .map(|row| Granted {
                app: row.app,
                what: row.what,
                since: row.since,
            }))
    }

    async fn revoke(&self, app: String) -> Result<()> {
        mine()?;
        Table::<Permission>::new().erase(&app).await?;
        // Taken back on purpose: the app is asked about again, also in
        // this session.
        state(|s| s.refused.remove(&app));
        emit().permission_changed(app);
        Ok(())
    }

    async fn requests(&self, page: Page) -> Result<Connection<Asking>> {
        mine()?;
        Ok(Table::<Asked>::new().range(page).await?.map(asking))
    }

    async fn pending_request(&self, id: String) -> Result<Option<Asking>> {
        mine()?;
        Ok(Table::<Asked>::new().get(&id).await?.map(asking))
    }

    async fn answer_request(&self, id: String, allow: bool) -> Result<()> {
        // The decision is the user's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        mine()?;
        let Some(row) = Table::<Asked>::new()
            .get(&id)
            .await?
            .filter(|row| row.what == what::RESOLVE)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        let done = Batch::new().erase::<Asked>(&id);
        if allow {
            done.put(&Permission {
                app: row.app.clone(),
                what: row.what.clone(),
                since: pcp::now_ms() / 1000,
            })
            .commit()
            .await?;
            state(|s| s.refused.remove(&row.app));
        } else {
            // Refused: nothing is saved; not asked about again in this session.
            done.commit().await?;
            state(|s| s.refused.insert(row.app.clone()));
        }
        emit().permission_changed(row.app);
        emit().requests_changed();
        // Done: the client goes back to where the user was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }

    async fn choose(&self, id: String, account: String) -> Result<()> {
        mine()?;
        loaded().await?;
        let Some(row) = Table::<Asked>::new()
            .get(&id)
            .await?
            .filter(|row| row.what == what::PICK)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        let account = account.trim().to_string();
        if !account.is_empty() && Table::<Kept>::new().get(&account).await?.is_none() {
            return Err(Error::new(format!("{account} is not in your contacts")));
        }
        // The request is done and the choice is on record together: the
        // app takes it when its call is delivered once more (or, where
        // the user decided on another page, when it asks again).
        Batch::new()
            .erase::<Asked>(&id)
            .put(&Chosen {
                app: row.app,
                account,
                chosen_at: pcp::now_ms(),
            })
            .commit()
            .await?;
        emit().requests_changed();
        host::dismiss(id).await
    }

    async fn answer_suggestion(&self, id: String, add: bool, nickname: String) -> Result<Outcome> {
        // As every decision: the user's, made in this app's own view.
        mine()?;
        loaded().await?;
        let Some(row) = Table::<Asked>::new()
            .get(&id)
            .await?
            .filter(|row| row.what == what::ADD)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        let (account, _, back) = suggestion(&row.text);
        let mut added = false;
        if add {
            // A contact already: it stays as the user has it, and the app
            // is told what the user just saw and confirmed.
            if Table::<Kept>::new().get(&account).await?.is_none() {
                let kept = match clean(&account, &nickname, "") {
                    Ok(kept) => kept,
                    Err(outcome) => return Ok(outcome),
                };
                let mut names = BTreeSet::new();
                to_ask(&kept, true, &mut names);
                let exist = known(&names).await?;
                let outcome = place(kept, true, &exist).await?;
                // (A nickname that is taken, say: the request waits, and the user chooses another.)
                if !outcome.done() {
                    return Ok(outcome);
                }
                emit().contacts_changed();
            }
            added = true;
        }
        Batch::new()
            .erase::<Asked>(&id)
            .put(&Suggested {
                app: row.app.clone(),
                account,
                added,
                answered_at: pcp::now_ms(),
            })
            .commit()
            .await?;
        emit().requests_changed();
        host::dismiss(id.clone()).await?;
        // (On a page of its own the host sends the person back to the app that asked; in the dock nobody navigates.)
        if !back.is_empty() {
            let asker = if row.origin.is_empty() {
                row.app
            } else {
                row.origin
            };
            let _ = host::dismiss_to(id, asker, back).await;
        }
        Ok(Outcome::default())
    }
}

/// A path of the asking app's site, and nothing that could name another.
fn suggestion_back(back: &str) -> bool {
    back.len() <= 512
        && back.starts_with('/')
        && !back.starts_with("//")
        && !back.contains('\\')
        && !back.chars().any(char::is_control)
}

/// The account, the nickname offered and the way back of a `what::ADD` request's text.
fn suggestion(text: &str) -> (String, String, String) {
    let mut lines = text.splitn(3, '\n');
    let mut next = || lines.next().unwrap_or_default().to_string();
    (next(), next(), next())
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Kept, Listed, Nick, Seen, Setting, Permission, Asked, Chosen, Suggested],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Contacts, &m.method, &m.body).await
    },
}
