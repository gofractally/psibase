//! The contacts app's client plugin: `contacts`'s `/client/client-plugin.wasm`.
//!
//! WHERE THE LIST LIVES. In the persistent table `Contact`, kept by the
//! host for this device and this user (the host keys what it keeps by
//! network, user and app). Nothing of it is on the chain, and no other
//! app's plugin can read the table.
//!
//! WHAT A VIEW SHOWS IS A LIVE QUERY (`live`, `contacts_client_api::live`),
//! answered from what the plugin HOLDS ([`Held`]): its rows are read once
//! after it starts, into memory, in the order the list is shown in and by
//! nickname; from then on every row this plugin writes or erases is folded
//! into what is held as the host confirms it ([`wrote`]), and every open
//! query is answered again. Nothing is read again because something
//! changed, and no view is sent an event to read by.
//!
//! WHAT IT ASKS OF OTHERS.
//! - Its own service, by query through the host: whether an account
//!   exists ([`known`]). A client plugin can query no other service.
//! - Profiles' client plugin, through the broker: PEOPLE ARE SHOWN THROUGH
//!   PROFILES (display name, picture, the few words an account says of
//!   itself), unless the user turned that off (`show_profiles`). ONE LIVE
//!   QUERY of Profiles' plugin is kept open for the accounts the open
//!   queries here show (`people`): what it answers is held, and each of
//!   its answers is the next answer of the queries here. The list never
//!   waits for it. Whether Contacts may read is Profiles' to decide and to
//!   ask the user (once; a no is kept there): its live query says which,
//!   and asks nobody; Contacts asks in so many words (`request_permission`)
//!   the first time a list is shown, and when the user says "Show them".
//!
//! WHAT OTHER APPS GET. One contact the user picks (`pick`), the account
//! a name stands for (`resolve`, once the user allowed that app), or the
//! word that an account they suggested is a contact now (`suggest`: the
//! user adds it here, in this app's own view, or does not).
//! See the head of the interface (`api`).

pub use contacts_client_api as api;

mod people;
pub mod query;
mod text;

use api::{events, problem, what, ApiHandler, Contact, Imported, Outcome, Skipped};
use psibase::AccountNumber;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Batch, Error, Notify, Page, Remote,
    Result, Row, Signal, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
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
table!(Kept as "Contact", shared, String, |row| row.account.clone());

/// A choice of the user's that is kept on this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Setting {
    pub name: String,
    pub on: bool,
}
table!(Setting, shared, String, |row| row.name.clone());

/// The setting: names and pictures are read from Profiles.
const SHOW_PROFILES: &str = "show-profiles";

/// An app the user let ask which account a name stands for.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permission {
    pub app: String,
    pub what: String,
    pub since: u64,
}
table!(Permission, shared, String, |row| row.app.clone());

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
table!(Asked, local, String, |row| row.id.clone());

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
table!(Chosen, local, String, |row| row.app.clone());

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
table!(Suggested, local, String, |row| row.app.clone());

/// For how long a choice waits for the app that asked. After that it is
/// nothing: an app does not get, tomorrow, what the user chose today.
const CHOICE_GOOD_MS: u64 = 10 * 60_000;

/// How many accounts one query asks about.
const KNOWN_AT_ONCE: usize = 50;

/// WHAT THE PLUGIN HOLDS OF ITS OWN ROWS, in memory: what every live query
/// is answered from. Read once ([`loaded`]), then kept by [`wrote`].
#[derive(Debug, Default)]
pub struct Held {
    /// The contacts, by account.
    rows: BTreeMap<String, Kept>,
    /// THE ORDER THE LIST IS SHOWN IN: (the name shown in lower case, the
    /// account), sorted. A window of the list is a slice of it.
    listed: Vec<(String, String)>,
    /// WHOSE A NICKNAME IS: (the nickname in lower case, the account),
    /// sorted. The nicknames that begin with some letters are a slice of it.
    nicks: Vec<(String, String)>,
    /// The apps that may look up names, by app.
    pub permissions: BTreeMap<String, Permission>,
    /// The requests that wait, by id.
    pub asked: BTreeMap<String, Asked>,
    /// The setting `SHOW_PROFILES`.
    pub profiles_on: bool,
}

fn sort_of(row: &Kept) -> String {
    if row.nickname.is_empty() {
        row.account.clone()
    } else {
        row.nickname.to_lowercase()
    }
}

/// Where the nicknames that begin with `prefix` are in `nicks`.
fn begins(nicks: &[(String, String)], prefix: &str) -> (usize, usize) {
    let from = nicks.partition_point(|(nick, _)| nick.as_str() < prefix);
    let many = nicks[from..].partition_point(|(nick, _)| nick.starts_with(prefix));
    (from, from + many)
}

impl Held {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn row(&self, account: &str) -> Option<&Kept> {
        self.rows.get(account)
    }

    /// The account a nickname (in lower case) is the name of.
    pub fn nick(&self, nick: &str) -> Option<&String> {
        self.nicks
            .binary_search_by(|(n, _)| n.as_str().cmp(nick))
            .ok()
            .map(|at| &self.nicks[at].1)
    }

    /// `row` is in the list from now on, in its place (instead of what was
    /// there of its account).
    pub fn put(&mut self, row: Kept) {
        self.take(&row.account);
        let at = (sort_of(&row), row.account.clone());
        let place = self.listed.binary_search(&at).unwrap_or_else(|at| at);
        self.listed.insert(place, at);
        if !row.nickname.is_empty() {
            let at = (row.nickname.to_lowercase(), row.account.clone());
            let place = self.nicks.binary_search(&at).unwrap_or_else(|at| at);
            self.nicks.insert(place, at);
        }
        self.rows.insert(row.account.clone(), row);
    }

    /// The contact of `account` is in the list no more.
    fn take(&mut self, account: &str) -> Option<Kept> {
        let before = self.rows.remove(account)?;
        if let Ok(at) = self
            .listed
            .binary_search(&(sort_of(&before), before.account.clone()))
        {
            self.listed.remove(at);
        }
        if !before.nickname.is_empty() {
            if let Ok(at) = self
                .nicks
                .binary_search(&(before.nickname.to_lowercase(), before.account.clone()))
            {
                self.nicks.remove(at);
            }
        }
        Some(before)
    }

    /// A WINDOW OF THE LIST: `first` contacts after the first `skip`, of
    /// all of them or of those whose nickname begins with `prefix` (in
    /// lower case), and how many there are in all. A slice of what is kept
    /// in order: nothing is walked to find it.
    pub fn window(&self, skip: usize, first: usize, prefix: Option<&str>) -> (Vec<&Kept>, usize) {
        let all = match prefix {
            None => &self.listed[..],
            Some(prefix) => {
                let (from, to) = begins(&self.nicks, prefix);
                &self.nicks[from..to]
            }
        };
        let from = skip.min(all.len());
        let to = from.saturating_add(first).min(all.len());
        (
            all[from..to]
                .iter()
                .filter_map(|(_, account)| self.rows.get(account))
                .collect(),
            all.len(),
        )
    }

    /// Every contact, in the order shown.
    fn all(&self) -> Vec<Kept> {
        self.listed
            .iter()
            .filter_map(|(_, account)| self.rows.get(account).cloned())
            .collect()
    }
}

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
    /// Apps the user refused `resolve`, until this instance ends.
    refused: BTreeSet<String>,
    /// The nicknames (in lower case) of contacts that are being written: a
    /// nickname is taken from the moment it was looked at.
    taking: BTreeSet<String>,
    /// Profiles was asked, in so many words, whether Contacts may read,
    /// since the plugin started or the user last said "Show them".
    requested: bool,
    /// The accounts each open live query showed at its last answer, by the
    /// query's number here.
    shown: BTreeMap<u64, BTreeSet<String>>,
    queries: u64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static LOADED: Signal = Signal::new();
    static HELD: RefCell<Held> = RefCell::new(Held::default());
    /// What is held changed: each open query is evaluated again.
    static CHANGED: Signal = Signal::new();
    /// How often what is held was read from the host's tables.
    static LOADS: Cell<u64> = const { Cell::new(0) };
    /// How often the host confirmed a write of this plugin's own (`wrote`).
    static WRITES: Cell<u64> = const { Cell::new(0) };
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// What is held, to look at.
pub fn held<R>(f: impl FnOnce(&Held) -> R) -> R {
    HELD.with(|h| f(&h.borrow()))
}

/// WHAT IS HELD IS THIS, as given, with what Profiles is taken to have said
/// of accounts (`people`: account, the name it shows) and whether it lets
/// Contacts read. For the tests of this app's views, which answer the
/// queries they prepared with this plugin's own schema ([`query::Root`])
/// over rows they name; the plugin itself never calls it.
#[doc(hidden)]
pub fn hold(held: Held, people: &[(&str, &str)], refused: bool) {
    HELD.with(|h| *h.borrow_mut() = held);
    people::hold(people, refused);
}

/// Every open live query is evaluated again (and answered again if what it
/// selects is not what it said last).
pub(crate) fn announce() {
    CHANGED.with(Signal::notify_all);
}

/// THE HOST CONFIRMED A WRITE of this plugin's rows: `fold` makes the same
/// change in what is held, and every open query is answered again. Called
/// after the host's answer and never before it: what is held is what the
/// rows are, not what was asked for.
fn wrote(fold: impl FnOnce(&mut Held)) {
    WRITES.with(|w| w.set(w.get() + 1));
    HELD.with(|h| fold(&mut h.borrow_mut()));
    announce();
}

struct Contacts;

// (dock only, goes when the dock's carrier has live)
fn emit() -> events::api::Proxy<Notify> {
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
        return Err(Error::new(api::live::NOT_YOURS));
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

/// Reads the kept tables into memory, once (and again when the host says
/// one of them changed under the plugin: `rows_changed`). Every method that
/// looks at the list awaits this first.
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
    LOADS.with(|l| l.set(l.get() + 1));
    let mut read = Held::default();
    let mut page = Page::first(pcp::page::MAX_PAGE);
    loop {
        let rows = Table::<Kept>::new().range(page).await?;
        for row in rows.nodes() {
            read.put(row.clone());
        }
        if !rows.page_info.has_next_page {
            break;
        }
        page = Page::after(pcp::page::MAX_PAGE, rows.page_info.end_cursor.clone());
    }
    // PEOPLE ARE SHOWN THROUGH PROFILES unless the user turned that off
    // here (2026-12-10; until then it was off until turned on). Whether
    // Contacts may read is Profiles' to decide, and the user's there.
    read.profiles_on = Table::<Setting>::new()
        .get(&SHOW_PROFILES.to_string())
        .await?
        .map_or(true, |s| s.on);
    let all = Page::first(pcp::page::MAX_PAGE);
    for row in Table::<Permission>::new().range(all.clone()).await?.nodes() {
        read.permissions.insert(row.app.clone(), row.clone());
    }
    for row in Table::<Asked>::new().range(all).await?.nodes() {
        read.asked.insert(row.id.clone(), row.clone());
    }
    HELD.with(|h| *h.borrow_mut() = read);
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

/// THE HOST SAYS A KEPT TABLE CHANGED UNDER THIS PLUGIN: another instance of
/// it (another tab or window of the same person) wrote rows. What is held
/// is read again where the table is one it is read from; the runtime then
/// has every open query answered again (`export!`).
///
/// - A plugin that has read nothing yet reads nothing now: its first read
///   is of the rows as they are.
/// - A read that is under way may be of the rows as they were: it is waited
///   for, and the rows are read again.
/// - A write of this plugin's own that the host confirms while the rows are
///   read again (`wrote`) may be missing from what was read: the rows are
///   read once more, until a read saw no such write.
async fn rows_changed(change: pcp::table::Changed) -> Result<()> {
    if ![Kept::NAME, Setting::NAME, Permission::NAME, Asked::NAME].contains(&change.table.as_str())
    {
        return Ok(());
    }
    loop {
        match state(|s| s.phase) {
            Phase::New => return Ok(()),
            Phase::Loading => LOADED.with(Signal::clone).wait().await,
            Phase::Loaded => break,
        }
    }
    loop {
        let writes = WRITES.with(Cell::get);
        state(|s| s.phase = Phase::New);
        loaded().await?;
        if WRITES.with(Cell::get) == writes {
            return Ok(());
        }
    }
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
    let before = held(|h| h.row(&row.account).cloned());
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
        if held(Held::len) >= api::MAX_CONTACTS {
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
        if held(|h| h.row(&name).is_some()) || exist.get(&name) == Some(&true) {
            return Ok(trouble(
                problem::NICKNAME_IS_AN_ACCOUNT,
                format!("“{}” is the name of another account. Choose a nickname that is not an account's name.", row.nickname),
            ));
        }
    }
    // From here to the write nothing is awaited: the nickname is checked
    // and taken in one step (`taking`), and given back when the write is
    // answered.
    if !nick.is_empty() {
        if let Some(taken) = held(|h| h.nick(&nick).filter(|a| **a != row.account).cloned()) {
            return Ok(trouble(
                problem::NICKNAME_TAKEN,
                format!(
                    "You already call {taken} “{}”. A nickname is one contact's.",
                    row.nickname
                ),
            ));
        }
        if state(|s| s.taking.contains(&nick)) {
            return Err(Error::new("the contact was changed meanwhile: try again"));
        }
    }
    if let Some(taken) = held(|h| h.nick(&row.account).filter(|a| **a != row.account).cloned()) {
        return Ok(trouble(
            problem::NICKNAME_TAKEN,
            format!(
                "You call {taken} “{}”, which is this account's name. Change that nickname first.",
                row.account
            ),
        ));
    }
    if !nick.is_empty() {
        state(|s| s.taking.insert(nick.clone()));
    }
    let written = Table::<Kept>::new().put_if(&row, before.as_ref()).await;
    state(|s| s.taking.remove(&nick));
    if !written? {
        return Err(Error::new("the contact was changed meanwhile: try again"));
    }
    wrote(|held| held.put(row));
    Ok(Outcome::default())
}

fn profiles() -> profiles_client_api::api::Proxy<Remote> {
    profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
}

/// Asks Profiles, in so many words, whether Contacts may read (its
/// question is raised there once; it says `needs-user` until the user
/// decided, and its live query then says what they decided).
async fn request_profiles() -> Result<()> {
    profiles()
        .request_permission(
            profiles_client_api::what::PROFILES.to_string(),
            "to show the name and picture of each of your contacts".to_string(),
        )
        .await
}

/// One answer of a live query: the query run over what is held, after it
/// was read if it was not. What it shows of people is asked of Profiles
/// from here on (`people`): this answer does not wait for it.
async fn evaluate(query: &[u8], number: u64) -> Result<Live> {
    let user = host::user();
    if !user.is_empty() {
        loaded().await?;
    }
    let root = query::Root::new(user.clone());
    let answer = psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    if user.is_empty() {
        return Ok(Live {
            block: 0,
            pending: false,
            followed: true,
            answer,
        });
    }
    let shown = root.shown.take();
    let people = !shown.is_empty() || root.status.get();
    // (The first answer of a query a view just opened, or one more answer
    // of a query that is open.)
    let (all, opened): (BTreeSet<String>, bool) = state(|s| {
        let opened = s.shown.insert(number, shown).is_none();
        (s.shown.values().flatten().cloned().collect(), opened)
    });
    if held(|h| h.profiles_on) {
        // (Opened from this task: on a request this app's own view began.)
        people::want(all, opened);
        // THE FIRST LIST SHOWN ASKS: Profiles raises its question once.
        // (One contact looked up alone raises none.)
        if root.listed.get()
            && people::state() == profiles_client_api::live::state::NONE
            && !state(|s| std::mem::replace(&mut s.requested, true))
        {
            pcp::spawn(async {
                let _ = request_profiles().await;
                Ok(())
            });
        }
    } else {
        people::close();
    }
    let (block, pending, followed) = match people && held(|h| h.profiles_on) {
        true => people::as_of(),
        // (The user's own rows on this device: of no block, nothing of
        // them waits for the chain, and every change comes by itself.)
        false => (0, false, true),
    };
    Ok(Live {
        block,
        pending,
        followed,
        answer,
    })
}

/// An open live query's place among those whose accounts Profiles is
/// asked about: given up when the query is let go of.
struct Open(u64);

impl Drop for Open {
    fn drop(&mut self) {
        // (Not while the thread's state is being torn down.)
        let _ = STATE.try_with(|s| s.borrow_mut().shown.remove(&self.0));
    }
}

/// Writes down that `app` asks for `what` (once for an app and a thing,
/// however often it asks before the user decided), has the client bring
/// Contacts' view to the front for it, and gives the refusal the caller is
/// answered with at once: the user has to decide first. Nothing waits here.
async fn ask_user(app: &str, what: &str, text: &str, sentence: &str) -> Result<Error> {
    loaded().await?;
    let before = held(|h| {
        h.asked
            .values()
            .find(|row| row.app == app && row.what == what)
            .cloned()
    });
    // (A suggestion is of ONE account: an app that suggests another while
    // the first waits has the first taken back. One waits for an app.)
    let stale = before
        .as_ref()
        .filter(|row| what == what::ADD && row.text != text)
        .map(|row| row.id.clone());
    let id = match before.filter(|row| what != what::ADD || row.text == text) {
        Some(row) => row.id,
        None => {
            let row = Asked {
                id: format!("{app}-{what}-{}", pcp::now_ms()),
                app: app.to_string(),
                origin: host::origin(),
                what: what.to_string(),
                text: text.to_string(),
                asked_at: pcp::now_ms() / 1000,
            };
            // One write: the request that is taken back and the new one.
            let mut all = Batch::new().put(&row);
            if let Some(stale) = &stale {
                all = all.erase::<Asked>(stale);
            }
            all.commit().await?;
            let id = row.id.clone();
            wrote(|held| {
                if let Some(stale) = &stale {
                    held.asked.remove(stale);
                }
                held.asked.insert(row.id.clone(), row);
            });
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
        if held(|h| h.row(name).is_some()) {
            return Ok(Some(name.clone()));
        }
    }
    if let Some(account) = held(|h| h.nick(&text.trim().to_lowercase()).cloned()) {
        return Ok(Some(account));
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
        Ok(())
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
        card.lines.push(match held(Held::len) {
            0 => "No contacts yet".to_string(),
            1 => "1 contact, kept on this device".to_string(),
            n => format!("{n} contacts, kept on this device"),
        });
        let waiting = held(|h| h.asked.len());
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
        loaded().await?;
        if !held(|h| h.permissions.contains_key(&app)) {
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
        loaded().await?;
        Ok(held(|h| h.permissions.contains_key(&app)))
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

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        if !own_view() {
            return Err(Error::new(api::live::NOT_YOURS));
        }
        // (Withdrawn: this task is dropped where it waits, and its place with it.)
        let open = Open(state(|s| {
            s.queries += 1;
            s.queries
        }));
        let changed = CHANGED.with(Signal::clone);
        pcp::live::serve(&changed, || evaluate(&query, open.0)).await
    }

    // (dock only, goes when the dock's carrier has live)
    async fn contact(&self, account: String) -> Result<Option<Contact>> {
        mine()?;
        loaded().await?;
        let Some(name) = account_name(&account) else {
            return Ok(None);
        };
        Ok(held(|h| h.row(&name).cloned()).map(|row| Contact {
            account: row.account,
            nickname: row.nickname,
            note: row.note,
            added_at: row.added_at,
            ..Contact::default()
        }))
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
        let before = account_name(&account).and_then(|name| held(|h| h.row(&name).cloned()));
        let Some(before) = before else {
            return Ok(trouble(
                problem::NOT_A_CONTACT,
                format!("{} is not in your contacts.", account.trim()),
            ));
        };
        if !table.erase_if(&before.account, &before).await? {
            return Err(Error::new("the contact was changed meanwhile: try again"));
        }
        wrote(|held| {
            held.take(&before.account);
        });
        emit().contacts_changed();
        Ok(Outcome::default())
    }

    async fn export_list(&self) -> Result<String> {
        mine()?;
        loaded().await?;
        Ok(text::write(&held(Held::all)))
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
            let there = held(|h| h.row(&account).is_some());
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

    async fn show_profiles(&self, on: bool) -> Result<()> {
        mine()?;
        loaded().await?;
        Table::<Setting>::new()
            .put(&Setting {
                name: SHOW_PROFILES.to_string(),
                on,
            })
            .await?;
        state(|s| s.requested = on);
        if !on {
            people::close();
        }
        // (Every open query is answered again: without what Profiles says,
        // or with it once Profiles has answered the query opened for them.)
        wrote(|held| held.profiles_on = on);
        if !on || people::state() == profiles_client_api::live::state::GRANTED {
            return Ok(());
        }
        // Asked now, of Profiles, in so many words: Profiles decides
        // whether Contacts may read, and asks the user in its own view if
        // it has no answer yet. Its refusal is the view's to take, with
        // its kind (`needs-user`: the user decides in Profiles).
        request_profiles().await
    }

    async fn revoke(&self, app: String) -> Result<()> {
        mine()?;
        loaded().await?;
        Table::<Permission>::new().erase(&app).await?;
        // Taken back on purpose: the app is asked about again, also in
        // this session.
        state(|s| s.refused.remove(&app));
        wrote(|held| {
            held.permissions.remove(&app);
        });
        Ok(())
    }

    async fn answer_request(&self, id: String, allow: bool) -> Result<()> {
        // The decision is the user's, made in this app's own view: no
        // other app's plugin, and no other app's view, can give it.
        mine()?;
        loaded().await?;
        let Some(row) = held(|h| h.asked.get(&id).cloned()).filter(|row| row.what == what::RESOLVE)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        // THE DECISION IS ONE WRITE, and one answer of every open query.
        let done = Batch::new().erase::<Asked>(&id);
        if allow {
            let permission = Permission {
                app: row.app.clone(),
                what: row.what.clone(),
                since: pcp::now_ms() / 1000,
            };
            done.put(&permission).commit().await?;
            state(|s| s.refused.remove(&row.app));
            wrote(|held| {
                held.asked.remove(&id);
                held.permissions.insert(permission.app.clone(), permission);
            });
        } else {
            // Refused: nothing is saved; not asked about again in this session.
            done.commit().await?;
            state(|s| s.refused.insert(row.app.clone()));
            wrote(|held| {
                held.asked.remove(&id);
            });
        }
        // Done: the client goes back to where the user was, and the call
        // that needed this is delivered once more.
        host::dismiss(id).await
    }

    async fn choose(&self, id: String, account: String) -> Result<()> {
        mine()?;
        loaded().await?;
        let Some(row) = held(|h| h.asked.get(&id).cloned()).filter(|row| row.what == what::PICK)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        let account = account.trim().to_string();
        if !account.is_empty() && held(|h| h.row(&account).is_none()) {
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
        wrote(|held| {
            held.asked.remove(&id);
        });
        host::dismiss(id).await
    }

    async fn answer_suggestion(&self, id: String, add: bool, nickname: String) -> Result<Outcome> {
        // As every decision: the user's, made in this app's own view.
        mine()?;
        loaded().await?;
        let Some(row) = held(|h| h.asked.get(&id).cloned()).filter(|row| row.what == what::ADD)
        else {
            return Err(Error::new("that request is not waiting any more"));
        };
        let (account, _, back) = suggestion(&row.text);
        let mut added = false;
        if add {
            // A contact already: it stays as the user has it, and the app
            // is told what the user just saw and confirmed.
            if held(|h| h.row(&account).is_none()) {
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
        wrote(|held| {
            held.asked.remove(&id);
        });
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
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Kept, Setting, Permission, Asked, Chosen, Suggested],
    table_changed: rows_changed,
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Contacts, &m.method, &m.body).await
    },
}
