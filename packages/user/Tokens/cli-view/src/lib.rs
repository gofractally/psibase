//! The token wallet on a terminal: `tokens`'s `/cli/cli.wasm`.
//!
//! A view holds no logic AND NO WORDS OF ITS OWN for what the wallet says:
//! rows, sentences, forms, refusals, receipts and the liveness line are the
//! client plugin's answers (`accounts`, `waiting_rows`, `activity`, `form`,
//! `place`, `home`, `liveness`), the same a page draws. This view shows
//! pages of them, asks for the next page when a list is scrolled, and
//! turns keys into drafts. When the plugin says something changed it READS
//! AGAIN what it shows (`Watcher`: one call in flight, the newest answer
//! wins); it never folds an event into a list itself. It draws with
//! `ratatui` into a frame the client puts on the screen; it cannot draw
//! outside its region, and it never asks the user a question: what crosses
//! apps, and the vault's passphrase, are the client's to ask.
//!
//! What is the view's own: which key does what (and the line that says
//! so), the column headings of its tables, the command line (a command's
//! words are a form's fields, in the form's order), and the screens the
//! plugin does not answer display-ready yet (the issuer's table, the
//! permissions table, the approval of another app's request, a token's
//! facts).

mod draw;
pub use draw::icon_text;

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{
    self as pcp, host, Connection, Page, PageInfo, Remote, Result, Watcher,
};
use std::cell::RefCell;
use tokens_client_api::{self as api, events::ApiHandler as EventsHandler};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Balances,
    Waiting,
    Activity,
    Requests,
    Issuer,
    Permissions,
    /// The user's own sub-accounts.
    Subs,
}

pub const TABS: [Tab; 7] = [
    Tab::Balances,
    Tab::Waiting,
    Tab::Activity,
    Tab::Requests,
    Tab::Issuer,
    Tab::Permissions,
    Tab::Subs,
];

/// A list as the view holds it: the pages asked for so far, joined.
pub struct List<T> {
    pub rows: Vec<T>,
    pub info: PageInfo,
    pub selected: usize,
    pub loaded: bool,
    /// A page is being asked for.
    pub loading: bool,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        List {
            rows: Vec::new(),
            info: PageInfo::default(),
            selected: 0,
            loaded: false,
            loading: false,
        }
    }
}

impl<T> List<T> {
    fn set(&mut self, page: Connection<T>) {
        self.info = page.page_info;
        self.rows = page.edges.into_iter().map(|e| e.node).collect();
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.loaded = true;
        self.loading = false;
    }
    fn append(&mut self, page: Connection<T>) {
        self.info.has_next_page = page.page_info.has_next_page;
        self.info.end_cursor = page.page_info.end_cursor;
        self.rows.extend(page.edges.into_iter().map(|e| e.node));
        self.loaded = true;
        self.loading = false;
    }
    pub fn current(&self) -> Option<&T> {
        self.rows.get(self.selected)
    }
    /// Moves the selection. `true`: it is near the end of what is loaded
    /// and more exists: the next page is wanted.
    fn step(&mut self, by: isize) -> bool {
        let last = self.rows.len().saturating_sub(1) as isize;
        self.selected = (self.selected as isize + by).clamp(0, last.max(0)) as usize;
        self.info.has_next_page && !self.loading && self.selected + 2 >= self.rows.len()
    }
    /// The first page again, as long as what is loaded (so that a list
    /// that was scrolled stays as long).
    fn again(&mut self, size: u32) -> Page {
        self.loading = true;
        Page::first((self.rows.len() as u32).clamp(size, pcp::page::MAX_PAGE))
    }
}

/// A form being filled in: the plugin's form, the draft the keys type
/// into, and which field has them.
pub struct Ticket {
    pub form: api::Form,
    pub draft: api::Draft,
    pub focus: usize,
}

impl Ticket {
    /// The plugin's form for a draft, with the draft holding what the
    /// fields show (so that what is seen is what is edited).
    fn new(form: api::Form, mut draft: api::Draft) -> Ticket {
        for field in &form.fields {
            if draft.get(&field.name).is_empty() && !field.value.is_empty() && !fixed(field) {
                draft.set(&field.name, field.value.clone());
            }
        }
        // Start at the first field that is still to be filled; never in
        // one a link fixed.
        let free = |f: &api::Field| !fixed(f);
        let focus = form
            .fields
            .iter()
            .position(|f| free(f) && draft.get(&f.name).is_empty())
            .or_else(|| form.fields.iter().position(free))
            .unwrap_or(0);
        Ticket { form, draft, focus }
    }

    /// The next field from `focus` that can be typed into, going `by` (1
    /// or -1) around; `None`: every field is fixed.
    fn free_from(&self, by: isize) -> Option<usize> {
        let len = self.form.fields.len() as isize;
        (1..=len)
            .map(|step| (self.focus as isize + by * step).rem_euclid(len) as usize)
            .find(|at| !fixed(&self.form.fields[*at]))
    }
}

/// What a link asked for and the user does not edit (the plugin says so).
pub fn fixed(field: &api::Field) -> bool {
    field.fixed == Some(true)
}

/// The limits of "and in future" on the approval screen: each, total, days.
#[derive(Default, Clone)]
pub struct Limits {
    pub fields: Vec<String>,
    pub focus: usize,
}

pub enum Mode {
    Normal,
    Form(Box<Ticket>),
    Command(String),
    /// A token's details.
    Token(api::TokenInfo),
    /// Another app's request that the user decides here: the client
    /// brought this view forward for it (or the user opened it from the
    /// Permissions screen). The whole screen is this.
    Asking(Box<Approval>),
}

/// The approval screen: the request AS THE PLUGIN RECORDED IT (nothing of
/// it comes from anywhere else), and the limits the user is setting, if
/// they chose "and in future".
pub struct Approval {
    pub request: api::Requested,
    /// The token's label ("psi", "alice.gold", "alice.#7"): of the token
    /// the request is about, or of a payment's first line.
    pub token: String,
    /// For a payment: the label of each line's token, in the lines' order.
    pub tokens: Vec<String>,
    /// The limits of a standing permission, being set: each, total, days.
    pub limits: Option<Limits>,
}

/// The amber caution ("anyone can make an account with a name close to one
/// you know") on an approval screen for a request the wallet has ON
/// RECORD: off. Such a request is identified by the client's stamp, not by
/// a name somebody typed; the name is the largest thing on the screen and
/// on the approve key either way. One switch, here, until the owner says
/// whether a FIRST approval shows it.
pub const CAUTION_FOR_A_KNOWN_REQUEST: bool = false;

/// A day as it is written: 2026-12-02 (UTC), from seconds since 1970.
pub fn day(seconds: u64) -> String {
    // Days to a civil date (the proleptic Gregorian calendar).
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

pub struct Wallet {
    screen: Option<Screen>,
    pub tab: Tab,
    pub mode: Mode,
    /// The row selected in the Sub-accounts screen.
    pub sub_selected: usize,
    pub summary: Option<api::Summary>,
    /// The head of the first screen, and the liveness line.
    pub home: Option<api::Home>,
    /// The user's tokens, each with its three figures: yours, held for
    /// you, held by you (Balances).
    pub tokens: List<api::TokenFigures>,
    /// The user's accounts (Sub-accounts shows the user's own among them).
    pub accounts: List<api::AccountRow>,
    pub waiting: List<api::WaitingRow>,
    pub activity: List<api::ActivityRow>,
    pub requests: List<api::Request>,
    pub owned: List<api::TokenInfo>,
    pub permissions: List<api::StandingPermission>,
    /// What other apps asked that waits for the user's decision.
    pub asked: Vec<api::Asking>,
    /// The balances of the token that is open, in three groups; the row
    /// the selection is on among them ([`Wallet::token_rows`]); and
    /// whether the token's facts are shown over them (i).
    pub groups: Option<api::Groups>,
    pub group_selected: usize,
    pub facts: bool,
    /// The token whose screen a form was opened from: when the form is
    /// done or left, that screen is shown again.
    back: Option<api::TokenInfo>,
    /// The display names of the accounts shown, as Profiles gave them
    /// through the wallet's plugin ("": it has none). What a view holds
    /// to draw with; asked for an account at a time, as accounts are shown.
    pub names: std::collections::BTreeMap<String, String>,
    /// The user did not let the wallet read profiles: not asked for again
    /// in this run of the view.
    names_refused: bool,
    /// What the last command came to, or what is going on.
    /// A form is being asked of the plugin (opened, or checked before it
    /// is sent): the keys typed meanwhile wait, in order, for its answer,
    /// so that none is taken for a key of the screen behind.
    opening: bool,
    draining: bool,
    typed_ahead: std::collections::VecDeque<Key>,
    pub message: String,
    /// The accounts written `@name` in it (the plugin's list).
    pub message_names: Vec<String>,
    pub failed: bool,
    pub busy: bool,
}

thread_local! {
    static WALLET: RefCell<Wallet> = RefCell::new(Wallet {
        screen: None,
        tab: Tab::Balances,
        mode: Mode::Normal,
        sub_selected: 0,
        summary: None,
        home: None,
        tokens: List::default(),
        accounts: List::default(),
        waiting: List::default(),
        activity: List::default(),
        requests: List::default(),
        owned: List::default(),
        permissions: List::default(),
        asked: Vec::new(),
        groups: None,
        group_selected: 0,
        facts: false,
        back: None,
        names: std::collections::BTreeMap::new(),
        names_refused: false,
        opening: false,
        draining: false,
        typed_ahead: std::collections::VecDeque::new(),
        message: String::new(),
        message_names: Vec::new(),
        failed: false,
        busy: false,
    });
    // One read in flight for each thing shown; the newest answer wins.
    static SUMMARY: Watcher = Watcher::new();
    static BALANCES: Watcher = Watcher::new();
    static ACCOUNTS: Watcher = Watcher::new();
    static WAITING: Watcher = Watcher::new();
    static ACTIVITY: Watcher = Watcher::new();
    static REQUESTS: Watcher = Watcher::new();
    static OWNED: Watcher = Watcher::new();
    static PERMISSIONS: Watcher = Watcher::new();
    static HELD: Watcher = Watcher::new();
    static NAMES: Watcher = Watcher::new();
    static DECISIONS: Watcher = Watcher::new();
    static HOME: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Wallet) -> R) -> R {
    WALLET.with(|w| f(&mut w.borrow_mut()))
}

/// The app's client plugin: the only thing a view may call.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn redraw() {
    with(|w| {
        if let Some(mut screen) = w.screen.take() {
            screen.draw(|frame| draw::wallet(frame, w));
            w.screen = Some(screen);
        }
    });
}

/// A failure as a person is told it: the sentence, and for the kinds that
/// need it, what it means.
fn words(error: &pcp::Error) -> String {
    match error.kind() {
        // One of the wallet's commands: the plugin's sentence is all of it.
        pcp::kind::UNKNOWN_OUTCOME if error.text().contains(api::NOT_KNOWN) => {
            error.text().to_string()
        }
        pcp::kind::UNKNOWN_OUTCOME => {
            format!("No word came back ({}): it may still have happened. See Requests and your balance.", error.text())
        }
        pcp::kind::CHAIN => format!("The chain refused it: {}", error.text()),
        pcp::kind::KEY_REPLACED => {
            "This account's key was replaced: sign in again (the sign-in screen is coming up)."
                .to_string()
        }
        pcp::kind::INSTANCE_ENDED => "The wallet was started again: ask once more.".to_string(),
        pcp::kind::OUT_OF_FUEL => format!(
            "Out of fuel: {}. Buy fuel (or turn auto-fill on) in the network's resource app.",
            error.text()
        ),
        pcp::kind::REFUSED => format!(
            "The network did not answer the wallet's question: {}. It is asked again shortly.",
            error.text()
        ),
        _ => error.text().to_string(),
    }
}

fn say(result: &Result<String>) {
    with(|w| {
        w.busy = false;
        w.message_names.clear();
        match result {
            Ok(text) => {
                w.message = text.clone();
                w.failed = false;
            }
            Err(error) => {
                w.message = words(error);
                w.failed = true;
            }
        }
    });
    redraw();
}

/// What the plugin says a command did: its words, with the names in them.
fn told(result: Result<api::Receipt>) {
    match result {
        Ok(receipt) => {
            say(&Ok(receipt.text.unwrap_or_default()));
            with(|w| w.message_names = receipt.names.unwrap_or_default());
            redraw();
        }
        Err(error) => say(&Err(error)),
    }
}

impl Wallet {
    /// The sub-accounts among the accounts: the user's own, other than the
    /// balances.
    pub fn subs(&self) -> Vec<&api::AccountRow> {
        self.accounts
            .rows
            .iter()
            .filter(|r| r.keeper.is_empty() && !r.address.is_own())
            .collect()
    }
    /// The row the selection is on, in the Sub-accounts screen.
    fn sub(&self) -> Option<&api::AccountRow> {
        self.subs().get(self.sub_selected).copied()
    }
}

impl Wallet {
    /// How many rows a list has room for: what a page is sized by.
    fn page_size(&self) -> u32 {
        let rows = self.screen.as_ref().map_or(24, |s| s.size().1);
        (rows.saturating_sub(8) as u32).clamp(5, pcp::page::MAX_PAGE)
    }
}

// ---------------------------------------------------------------------
// Reading what is shown. Each read goes through its `Watcher`: asked for
// again by an event while a read is out, it is read once more after.

async fn load_summary() -> Result<()> {
    let watcher = SUMMARY.with(Watcher::clone);
    watcher
        .run(|| async {
            let summary = plugin().summary().await?;
            with(|w| w.summary = Some(summary));
            Ok(())
        })
        .await
}

macro_rules! reader {
    ($load:ident, $watch:ident, $list:ident, |$page:ident| $call:expr) => {
        async fn $load() -> Result<()> {
            let watcher = $watch.with(Watcher::clone);
            watcher
                .run(|| async {
                    let $page = with(|w| {
                        let size = w.page_size();
                        w.$list.again(size)
                    });
                    let rows = $call.await?;
                    with(|w| w.$list.set(rows));
                    Ok(())
                })
                .await
        }
    };
}

// (A terminal has no word from the billing service of the user's credit
// with it: the plugin is told none, and says of fuel what the token
// service holds.)
reader!(load_balances, BALANCES, tokens, |page| plugin()
    .figures(None, page));
reader!(load_accounts, ACCOUNTS, accounts, |page| plugin()
    .accounts(0, page));
reader!(load_waiting, WAITING, waiting, |page| plugin()
    .waiting_rows(page, false));
reader!(load_requests, REQUESTS, requests, |page| plugin()
    .requests(page));
async fn load_permissions() -> Result<()> {
    let watcher = PERMISSIONS.with(Watcher::clone);
    watcher
        .run(|| async {
            let page = with(|w| {
                let size = w.page_size();
                w.permissions.again(size)
            });
            let rows = plugin().permissions(page).await?;
            let whole = !rows.page_info.has_next_page;
            with(|w| w.permissions.set(rows));
            // Those given on a payment request (each for one destination):
            // after the others, once those are all here.
            if whole {
                let to = plugin()
                    .payment_permissions(Page::first(pcp::page::MAX_PAGE))
                    .await?;
                with(|w| {
                    w.permissions
                        .rows
                        .extend(to.edges.into_iter().map(|e| e.node))
                });
            }
            Ok(())
        })
        .await
}

/// The head of the screen: how many tokens, what waits, the liveness line.
async fn load_home() -> Result<()> {
    let watcher = HOME.with(Watcher::clone);
    watcher
        .run(|| async {
            let home = plugin().home().await?;
            with(|w| w.home = Some(home));
            Ok(())
        })
        .await
}

/// The balances of the token that is open, in their three groups.
async fn load_of_token() -> Result<()> {
    let watcher = HELD.with(Watcher::clone);
    watcher
        .run(|| async {
            let Some(token) = with(|w| match &w.mode {
                Mode::Token(token) => Some(token.id),
                _ => None,
            }) else {
                return Ok(());
            };
            let groups = plugin().groups(token, None, 0).await?;
            with(|w| {
                // (Answered for the token that is open still.)
                if matches!(&w.mode, Mode::Token(open) if open.id == token)
                    || w.back.as_ref().is_some_and(|open| open.id == token)
                {
                    w.groups = Some(groups);
                    let last = w.token_rows().len().saturating_sub(1);
                    w.group_selected = w.group_selected.min(last);
                }
            });
            Ok(())
        })
        .await
}

async fn load_activity() -> Result<()> {
    let watcher = ACTIVITY.with(Watcher::clone);
    watcher
        .run(|| async {
            let page = with(|w| {
                let size = w.page_size();
                w.activity.again(size)
            });
            let rows = plugin().activity(0, None, page).await?;
            with(|w| w.activity.set(rows));
            Ok(())
        })
        .await
}

async fn load_owned() -> Result<()> {
    let watcher = OWNED.with(Watcher::clone);
    watcher
        .run(|| async {
            let page = with(|w| {
                let size = w.page_size();
                w.owned.again(size)
            });
            let rows = plugin().issued_tokens(page).await?;
            with(|w| w.owned.set(rows));
            Ok(())
        })
        .await
}

/// The display names of the accounts the lists show and the view does not
/// know yet: one call an account, in turn. The first may make Profiles ask
/// the user whether the wallet may read profiles at all; refused, the
/// plain account names stay and nothing more is asked in this run.
async fn load_names() {
    let watcher = NAMES.with(Watcher::clone);
    let _ = watcher
        .run(|| async {
            loop {
                let next = with(|w| {
                    if w.names_refused {
                        return None;
                    }
                    let me = w
                        .summary
                        .as_ref()
                        .map(|s| s.user.clone())
                        .unwrap_or_default();
                    // The accounts the plugin's sentences name.
                    let shown = w
                        .waiting
                        .rows
                        .iter()
                        .flat_map(|t| t.shown.names.clone())
                        .chain(w.activity.rows.iter().flat_map(|a| a.names.clone()));
                    let mut wanted = shown.filter(|account| {
                        !account.is_empty()
                            && !api::same_account(account, &me)
                            && !w.names.contains_key(account)
                    });
                    wanted.next()
                });
                let Some(account) = next else { return Ok(()) };
                match plugin().profile_of(account.clone()).await {
                    Ok(person) => {
                        with(|w| {
                            w.names
                                .insert(account, person.map(|p| p.display_name).unwrap_or_default())
                        });
                        redraw();
                    }
                    // Declined, or left undecided (the user came back
                    // from Profiles without answering): the plain names,
                    // and Profiles is not brought up again in this run.
                    Err(error)
                        if matches!(error.kind(), pcp::kind::DECLINED | pcp::kind::NEEDS_USER) =>
                    {
                        with(|w| w.names_refused = true);
                        return Ok(());
                    }
                    // Not known now (the profiles app is not there, the
                    // node did not answer): the plain name, without asking
                    // for this account again.
                    Err(_) => {
                        with(|w| w.names.insert(account, String::new()));
                    }
                }
            }
        })
        .await;
}

async fn load(tab: Tab) -> Result<()> {
    match tab {
        Tab::Balances => load_balances().await,
        Tab::Waiting => {
            load_waiting().await?;
            redraw();
            load_names().await;
            Ok(())
        }
        Tab::Activity => {
            load_activity().await?;
            redraw();
            load_names().await;
            Ok(())
        }
        Tab::Requests => load_requests().await,
        Tab::Issuer => load_owned().await,
        Tab::Permissions => load_permissions().await,
        Tab::Subs => load_accounts().await,
    }
}

impl Wallet {
    fn loaded(&self, tab: Tab) -> bool {
        match tab {
            Tab::Balances => self.tokens.loaded,
            Tab::Subs => self.accounts.loaded,
            Tab::Waiting => self.waiting.loaded,
            Tab::Activity => self.activity.loaded,
            Tab::Requests => self.requests.loaded,
            Tab::Issuer => self.owned.loaded,
            Tab::Permissions => self.permissions.loaded,
        }
    }
}

/// Something changed that `tab` shows: read again if the view holds it
/// (a list never opened is read when it is).
async fn changed(tab: Tab) -> Result<()> {
    if with(|w| w.loaded(tab)) {
        load(tab).await?;
        redraw();
    }
    Ok(())
}

/// The next page of the list that is shown: scrolling asks for more.
async fn load_more() -> Result<()> {
    let (tab, size) = with(|w| (w.tab, w.page_size()));
    macro_rules! more {
        ($list:ident, |$page:ident| $call:expr) => {{
            // A page may come back short, or empty with more to follow
            // (past the first rows a list is read from the network a
            // stretch at a time): asked again, a few times at most for one
            // movement; "more below" stays, and the next movement goes on.
            for _ in 0..3 {
                let cursor = with(|w| {
                    w.$list.loading = true;
                    w.$list.info.end_cursor.clone()
                });
                let $page = Page::after(size, cursor);
                let rows = $call.await?;
                let empty = rows.edges.is_empty() && rows.page_info.has_next_page;
                with(|w| w.$list.append(rows));
                if !empty {
                    break;
                }
            }
        }};
    }
    match tab {
        Tab::Balances => more!(tokens, |page| plugin().figures(None, page)),
        Tab::Subs => more!(accounts, |page| plugin().accounts(0, page)),
        Tab::Waiting => more!(waiting, |page| plugin().waiting_rows(page, false)),
        Tab::Activity => more!(activity, |page| plugin().activity(0, None, page)),
        Tab::Requests => more!(requests, |page| plugin().requests(page)),
        Tab::Issuer => more!(owned, |page| plugin().issued_tokens(page)),
        Tab::Permissions => more!(permissions, |page| plugin().permissions(page)),
    }
    Ok(())
}

async fn show(tab: Tab) {
    with(|w| {
        w.tab = tab;
        w.mode = Mode::Normal;
    });
    redraw();
    if !with(|w| w.loaded(tab)) {
        if let Err(error) = load(tab).await {
            say(&Err(error));
        }
    }
    redraw();
}

// ---------------------------------------------------------------------
// Commands

/// What other apps asked that waits for the user.
async fn load_decisions() -> Result<()> {
    let watcher = DECISIONS.with(Watcher::clone);
    watcher
        .run(|| async {
            let rows = plugin().decisions(Page::first(20)).await?;
            let mut asked: Vec<api::Asking> = rows
                .edges
                .into_iter()
                .map(|e| e.node)
                .filter(|a| a.status == api::decision::WAITING)
                .collect();
            // The oldest first (an id is random and says nothing of when):
            // of the same second, what moves tokens before what reads.
            let rank = |what: &str| match what {
                api::what::PAYMENT => 0,
                api::what::PERMISSION => 1,
                _ => 2,
            };
            asked.sort_by(|a, b| {
                (a.asked_at, rank(&a.what), &a.id).cmp(&(b.asked_at, rank(&b.what), &b.id))
            });
            with(|w| w.asked = asked);
            Ok(())
        })
        .await
}

/// What a key asked for that needs the plugin.
enum Act {
    Nothing,
    Quit,
    Show(Tab),
    More,
    /// A command line, as typed.
    Line(String),
    Details(u32),
    /// A form to open for a draft (the plugin says what it asks).
    Form(api::Draft),
    /// The form that is open is asked again: what was typed has problems
    /// or not, by the plugin's word. And whose name to show (send).
    Check(Option<String>),
    /// The form that is open is sent.
    Submit,
    /// A draft that is complete: done at once.
    Place(api::Draft),
    /// The user's decision of another app's request.
    Decide(String, bool),
    /// The same, approved with a standing permission of these limits.
    DecideStanding(String, String, String, String),
    /// A request that waits, opened from the Permissions screen.
    Open(String),
}

async fn token_named(name: &str) -> Result<api::TokenInfo> {
    plugin()
        .find_token(name.to_string())
        .await?
        .ok_or_else(|| pcp::Error::new(format!("there is no token {name}")))
}

/// `-` stands for an empty word.
fn word(text: &str) -> String {
    if text == "-" {
        String::new()
    } else {
        text.to_string()
    }
}

/// The commands of the command line: the words that begin one, the form
/// it is (`api::draft::*`), and what the command itself says of it
/// (`Draft::option`). A command's other words are its form's fields, in
/// the form's order; `-` leaves one empty and the last takes the rest.
const COMMANDS: [(&str, &str, &str); 27] = [
    ("send", api::draft::SEND, ""),
    ("burn", api::draft::BURN, ""),
    ("deposit", api::draft::DEPOSIT, ""),
    ("depositfor", api::draft::DEPOSIT_FOR, ""),
    ("withdraw", api::draft::WITHDRAW, ""),
    ("accept", api::draft::TOKEN_STATE, api::state::ACCEPT),
    ("ask", api::draft::TOKEN_STATE, api::state::ASK),
    ("reject", api::draft::TOKEN_STATE, api::state::REJECT),
    ("watch", api::draft::WATCH, "on"),
    ("unwatch", api::draft::WATCH, "off"),
    ("create", api::draft::CREATE, ""),
    ("mint", api::draft::MINT, ""),
    ("take", api::draft::TAKE, "destroy"),
    ("takeback", api::draft::TAKE, "keep"),
    ("freeze", api::draft::FREEZE, "on"),
    ("unfreeze", api::draft::FREEZE, "off"),
    ("flag", api::draft::FLAG, ""),
    ("icon", api::draft::ICON, ""),
    ("noicon", api::draft::REMOVE_ICON, ""),
    ("accepttoken", api::draft::ACCEPT_TOKEN, ""),
    ("sub new", api::draft::NEW_ACCOUNT, ""),
    ("sub in", api::draft::PUT_IN, ""),
    ("sub out", api::draft::TAKE_OUT, ""),
    ("sub move", api::draft::MOVE, ""),
    ("offer", api::draft::OFFER, ""),
    ("allow", api::draft::ALLOW, ""),
    ("revoke", api::draft::REVOKE, ""),
];

const HELP: &str = "send <to> <amount> <token> [memo] · burn <amount> <token> · deposit <amount> <token> <custodian> <type> [memo] · \
depositfor <amount> <token> <custodian> <beneficiary> <type> [memo] · withdraw <amount> <token> <custodian> <type> [tag] · \
accept|ask|reject <token> · watch|unwatch <token> · token <token> · create <name> <decimals> <at most> · mint <amount> <token> [memo] · \
take|takeback <amount> <token> <from> [memo] · freeze|unfreeze <token> <account> · flag <token> unrecallable|unfreezable|uncancellable|open-to-all on (for good) · flag <token> approves-holders on|off · \
holder allow|deny|forget <token> <account> · icon <token> <file> · noicon <token> · own <token> · \
sub new <name> <token> <amount> [keep] · sub in|out <name> <token> <amount> · sub move <from> <to> <token> <amount> · \
allow <app> <token> <each> <total> <days> · revoke <app> <token> · open <address of the wallet's> · q";

/// Whether doing this begins with a question to the plugin whose answer
/// decides what the next keys mean.
/// Whether a send form's receiver is an account of another network
/// (`name@network`): the plugin says so in the field's own words.
fn to_another_network(form: &api::Form) -> bool {
    form.fields.iter().any(|f| {
        f.name == "account" && f.value.contains('@') && f.problem.contains("is on another network")
    })
}

fn opens(act: &Act) -> bool {
    matches!(act, Act::Form(_) | Act::Submit | Act::Line(_))
}

/// The answer is here: the keys typed meanwhile, in order. One that asks
/// the plugin again stops this; whoever takes that answer goes on.
async fn opened() {
    if with(|w| {
        w.opening = false;
        std::mem::replace(&mut w.draining, true)
    }) {
        return;
    }
    loop {
        let Some(key) = with(|w| {
            if w.opening {
                None
            } else {
                w.typed_ahead.pop_front()
            }
        }) else {
            break;
        };
        let act = with(|w| {
            let act = w.on_key(&key);
            w.opening = opens(&act);
            act
        });
        if opens(&act) {
            // Its own answer goes on from here.
            let job: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> = Box::pin(run(act));
            pcp::spawn(async move {
                job.await;
                term::client().hint(with(|w| w.hint()).to_string());
                Ok(())
            });
            break;
        }
        let job: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> = Box::pin(run(act));
        job.await;
    }
    with(|w| w.draining = false);
}

/// What a form does when it is sent: the plugin places its draft, and
/// says what that did. An icon's file is the client's to read (the user
/// named it).
async fn send(form: api::Form) {
    placed(form.draft).await
}

async fn placed(draft: api::Draft) {
    if draft.kind == api::draft::ICON {
        let result = async {
            let image = term::ask_client()
                .file(draft.second.trim().to_string())
                .await?;
            plugin()
                .set_icon(draft.token, image, draft.option.clone())
                .await
        }
        .await;
        return told(result);
    }
    told(plugin().place(draft).await)
}

/// Every command the wallet has, as a line.
async fn line(text: String) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let failed = |why: String| say(&Err(pcp::Error::new(why)));
    match words.as_slice() {
        ["q"] | ["quit"] => return term::client().quit(),
        ["token", token] => {
            return match token_named(token).await {
                Ok(token) => {
                    with(|w| {
                        w.mode = Mode::Token(token);
                        w.busy = false;
                        w.message.clear();
                    });
                    let _ = load_of_token().await;
                    redraw();
                }
                Err(error) => say(&Err(error)),
            };
        }
        // An address of the wallet's, as a page is opened by one: the
        // plugin reads it, and what it asks for is a form.
        ["open", address] => {
            let (route, query) = address.split_once('?').unwrap_or((address, ""));
            return match plugin()
                .link(route.to_string(), query.to_string(), String::new())
                .await
            {
                Ok(linked) if !linked.problem.is_empty() => failed(linked.problem),
                // Asked about another account than this wallet's: nothing
                // is allowed from here, and why is the plugin's to say.
                Ok(linked) if !linked.user_note.is_empty() => {
                    failed(linked.user_note);
                    with(|w| w.message_names = linked.names);
                    redraw();
                }
                // A page that is not a form: the screen this view has for
                // it. (Which screens it has is the view's own.)
                Ok(linked) if linked.draft.kind.is_empty() => match linked.what.as_str() {
                    api::link::HOME => show(Tab::Balances).await,
                    api::link::HISTORY => show(Tab::Activity).await,
                    api::link::SETTINGS => show(Tab::Permissions).await,
                    api::link::ISSUER => show(Tab::Issuer).await,
                    api::link::TOKEN => {
                        let job: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>> =
                            Box::pin(run(Act::Details(linked.draft.token)));
                        job.await
                    }
                    other => failed(format!("the terminal wallet has no screen for {other}")),
                },
                Ok(linked) => {
                    open_form(linked.draft).await;
                    // Where the user is afterwards, in the plugin's words
                    // (it names the app, never an address a link wrote).
                    if !linked.back_note.is_empty() {
                        with(|w| {
                            w.message = linked.back_note;
                            w.message_names = linked.names;
                        });
                        redraw();
                    }
                }
                Err(error) => say(&Err(error)),
            };
        }
        // What a token's issuer records for an account: three verbs, each
        // the plugin's own command.
        ["holder", verb @ ("allow" | "deny" | "forget"), token, account] => {
            let token = match token_named(token).await {
                Ok(token) => token.id,
                Err(error) => return say(&Err(error)),
            };
            let account = account.to_string();
            return told(match *verb {
                "allow" => plugin().allow_holder(token, account).await,
                "deny" => plugin().deny_holder(token, account).await,
                _ => plugin().forget_holder(token, account).await,
            });
        }
        ["holder", ..] => {
            return failed("holder allow|deny|forget <token> <account>".to_string());
        }
        _ => {}
    }
    // The longest command the words begin with.
    let command = COMMANDS
        .iter()
        .filter(|(name, _, _)| {
            words.join(" ").starts_with(name) && words.len() >= name.split(' ').count()
        })
        .filter(|(name, _, _)| {
            let parts: Vec<&str> = name.split(' ').collect();
            words[..parts.len()] == parts[..]
        });
    let Some((name, kind, option)) = command.max_by_key(|(name, _, _)| name.len()) else {
        return failed(format!("commands: {HELP}"));
    };
    let rest = &words[name.split(' ').count()..];
    let mut draft = api::Draft {
        option: option.to_string(),
        ..api::Draft::of(kind)
    };
    // The form says which words these are.
    let asked = match plugin().form(draft.clone()).await {
        Ok(form) => form,
        Err(error) => return say(&Err(error)),
    };
    if asked.fields.is_empty() && !asked.problem.is_empty() {
        return failed(asked.problem);
    }
    let last = asked.fields.len().saturating_sub(1);
    for (i, field) in asked.fields.iter().enumerate() {
        let value = match rest.get(i) {
            Some(_) if i == last => rest[i..].join(" "),
            Some(text) => word(text),
            None => String::new(),
        };
        draft.set(&field.name, word(&value));
    }
    if rest.len() > asked.fields.len() && asked.fields.is_empty() {
        return failed(format!("commands: {HELP}"));
    }
    match plugin().form(draft).await {
        Ok(form) if form.ready => {
            opened().await;
            send(form).await
        }
        // What is wrong with it, in the plugin's words; a word that is
        // missing: how the command is written.
        Ok(form) => {
            let wrong = form
                .fields
                .iter()
                .find(|f| !f.problem.is_empty())
                .map(|f| format!("{}: {}", f.label, f.problem));
            let usage = || {
                let fields: Vec<String> = form
                    .fields
                    .iter()
                    .map(|f| {
                        if f.optional {
                            format!("[{}]", f.label.to_lowercase())
                        } else {
                            format!("<{}>", f.label.to_lowercase())
                        }
                    })
                    .collect();
                format!("{name} {}", fields.join(" "))
            };
            failed(if !form.problem.is_empty() {
                form.problem.clone()
            } else {
                wrong.unwrap_or_else(usage)
            })
        }
        Err(error) => say(&Err(error)),
    }
}

/// Opens the form for a draft: what it asks is the plugin's to say.
async fn open_form(draft: api::Draft) {
    match plugin().form(draft.clone()).await {
        // Nothing to fill in, and a reason: said, not drawn as a form.
        // (With what it was that could not be done: the form's title.)
        Ok(form) if form.fields.is_empty() && !form.problem.is_empty() => say(&Err(
            pcp::Error::new(format!("{}: {}", form.title, form.problem)),
        )),
        Ok(form) => {
            with(|w| {
                w.mode = Mode::Form(Box::new(Ticket::new(form, draft)));
                w.busy = false;
                w.failed = false;
                w.message.clear();
            });
            redraw();
        }
        Err(error) => say(&Err(error)),
    }
}

/// The open form, asked again with what was typed. Returns it if it is
/// still open.
async fn check_form() -> Option<api::Form> {
    let draft = with(|w| match &w.mode {
        Mode::Form(ticket) => Some(ticket.draft.clone()),
        _ => None,
    })?;
    match plugin().form(draft.clone()).await {
        Ok(form) => {
            with(|w| {
                if let Mode::Form(ticket) = &mut w.mode {
                    // (Typed on since it was asked: the next check says.)
                    if ticket.draft == draft {
                        ticket.form = form.clone();
                    }
                }
            });
            Some(form)
        }
        Err(error) => {
            say(&Err(error));
            None
        }
    }
}

async fn working() {
    with(|w| {
        w.busy = true;
        w.failed = false;
        w.message = "Working…".to_string();
        w.message_names.clear();
    });
    redraw();
}

/// Does what a key came to; and where a form that was opened from a
/// token's screen is done or left, shows that screen again, read anew
/// (what was done may have changed it).
async fn run(act: Act) {
    run_act(act).await;
    let again = with(|w| match (&w.mode, w.back.take()) {
        (Mode::Normal, Some(token)) => {
            w.mode = Mode::Token(token);
            true
        }
        (_, back) => {
            w.back = back;
            false
        }
    });
    if again {
        redraw();
        // (What a command just said stays on the foot line.)
        let _ = load_of_token().await;
        redraw();
    }
}

async fn run_act(act: Act) {
    match act {
        Act::Nothing => redraw(),
        Act::Quit => term::client().quit(),
        Act::Show(tab) => show(tab).await,
        Act::More => {
            redraw();
            if let Err(error) = load_more().await {
                say(&Err(error));
            }
            redraw();
        }
        Act::Line(text) => {
            working().await;
            line(text).await;
            opened().await;
        }
        Act::Form(draft) => {
            open_form(draft).await;
            opened().await;
        }
        Act::Check(name) => {
            redraw();
            check_form().await;
            redraw();
            if let Some(account) = name {
                if with(|w| !w.names_refused && !w.names.contains_key(&account)) {
                    match plugin().profile_of(account.clone()).await {
                        Ok(person) => {
                            with(|w| {
                                w.names.insert(
                                    account,
                                    person.map(|p| p.display_name).unwrap_or_default(),
                                )
                            });
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                pcp::kind::DECLINED | pcp::kind::NEEDS_USER
                            ) =>
                        {
                            with(|w| w.names_refused = true)
                        }
                        Err(_) => {}
                    }
                }
                redraw();
            }
        }
        Act::Submit => {
            working().await;
            match check_form().await {
                Some(form) if form.ready => {
                    with(|w| w.mode = Mode::Normal);
                    redraw();
                    opened().await;
                    send(form).await;
                }
                // A SEND TO AN ACCOUNT OF ANOTHER NETWORK ("bob@closed.net")
                // is the bridge's to make: Enter on such a form brings
                // the Bridge app's view to the front, and the wallet's
                // line says what to send there. (A view opens another
                // app's view; it hands it nothing: the bridge's own form
                // is filled in by the person, or by `clpsi send`.)
                Some(form) if form.kind == api::draft::SEND && to_another_network(&form) => {
                    let to = form
                        .fields
                        .iter()
                        .find(|f| f.name == "account")
                        .map(|f| f.value.trim().to_string())
                        .unwrap_or_default();
                    with(|w| {
                        w.busy = false;
                        w.mode = Mode::Normal;
                        w.message =
                            format!("{to} is on another network: the Bridge app is open for it.");
                    });
                    redraw();
                    term::client().open("bridge".to_string());
                    return;
                }
                // Not ready: the form stays, with what the plugin says is
                // wrong, and the keys go to the first field that needs them.
                Some(form) => with(|w| {
                    w.busy = false;
                    w.message.clear();
                    if let Mode::Form(ticket) = &mut w.mode {
                        let wrong = form.fields.iter().position(|f| !f.problem.is_empty());
                        let empty = form.fields.iter().position(|f| {
                            !f.optional && ticket.draft.get(&f.name).trim().is_empty()
                        });
                        if let Some(at) = wrong.or(empty) {
                            ticket.focus = at;
                        }
                    }
                }),
                None => {}
            }
            redraw();
            opened().await;
        }
        Act::Place(draft) => {
            working().await;
            placed(draft).await;
        }
        Act::Decide(id, allow) => decide(id, allow, None).await,
        Act::DecideStanding(id, each, total, days) => {
            decide(id, true, Some((each, total, days))).await
        }
        Act::Open(id) => {
            open_request(id).await;
            redraw();
        }
        Act::Details(id) => {
            let result = plugin().token(id).await;
            match result {
                Ok(Some(token)) => {
                    with(|w| {
                        w.groups = None;
                        w.group_selected = 0;
                        w.facts = false;
                        w.back = None;
                        w.mode = Mode::Token(token);
                    });
                    redraw();
                    // Its balances: the user's own, what is held for
                    // them, what they hold for others.
                    if let Err(error) = load_of_token().await {
                        say(&Err(error));
                    }
                    redraw();
                }
                Ok(None) => say(&Err(pcp::Error::new(format!("there is no token {id}")))),
                Err(error) => say(&Err(error)),
            }
        }
    }
}

/// Shows the request `id` for the user's decision, from what the plugin
/// recorded; or says why there is nothing to decide.
async fn open_request(id: String) {
    match plugin().request(id).await {
        Ok(request) if request.state == api::request_state::PENDING => {
            // The tokens' names, for the amounts: of each line of a
            // payment, or of the one token the request is about; a
            // request without a token has none. (Each token asked once.)
            let mut labels = std::collections::BTreeMap::new();
            for id in request
                .payments
                .iter()
                .map(|line| line.token)
                .chain([request.token])
                .filter(|id| *id != 0)
            {
                if !labels.contains_key(&id) {
                    let label = plugin()
                        .token(id)
                        .await
                        .ok()
                        .flatten()
                        .map(|t| t.label.clone())
                        .unwrap_or_else(|| format!("#{id}"));
                    labels.insert(id, label);
                }
            }
            let tokens: Vec<String> = request
                .payments
                .iter()
                .map(|line| labels[&line.token].clone())
                .collect();
            let token = labels
                .get(&request.token)
                .or(tokens.first())
                .cloned()
                .unwrap_or_default();
            with(|w| {
                w.mode = Mode::Asking(Box::new(Approval {
                    request,
                    token,
                    tokens,
                    limits: None,
                }));
                w.message.clear();
                w.failed = false;
            });
        }
        Ok(_) => say(&Ok("That request was decided already.".to_string())),
        Err(error) if api::is_no_request(&error) => say(&Ok(
            "No such request waits here: it was decided, withdrawn, or ran out of time."
                .to_string(),
        )),
        Err(error) => say(&Err(error)),
    }
}

/// The user's decision, to the plugin. Decided, the client goes back to
/// where the user was by itself; where to go is the plugin's answer, which
/// a terminal has no use for.
async fn decide(id: String, allow: bool, limits: Option<(String, String, String)>) {
    // The screen is left BEFORE the plugin is asked: the plugin says
    // "what waits has changed" while it decides, and a request still on
    // the screen then would be taken for one decided elsewhere. If the
    // decision fails (limits that cannot be given), the screen comes back.
    let shown = with(|w| match std::mem::replace(&mut w.mode, Mode::Normal) {
        Mode::Asking(approval) => Some(approval),
        other => {
            w.mode = other;
            None
        }
    });
    // What is said afterwards of a permission is what the USER set here,
    // never what the asker proposed.
    let set = limits.clone();
    let result = match limits {
        Some((each, total, days)) => match days.trim().parse::<u32>() {
            Ok(days) => plugin().decide_standing(id, each, total, days).await,
            Err(_) => Err(pcp::Error::new("days: a number from 1 to 366")),
        },
        None => plugin().decide(id, allow).await,
    };
    let Some(approval) = shown else {
        say(&result.map(|_| String::new()));
        return;
    };
    let (request, token) = (approval.request.clone(), approval.token.clone());
    if result.as_ref().is_err_and(|e| !api::is_no_request(e)) {
        with(|w| w.mode = Mode::Asking(approval));
    }
    // (A status line is plain text: a name in it has its @ and no colour.)
    let (asker, sender) = (
        format!("@{}", request.asker),
        format!("@{}", request.sender),
    );
    // (A payment of one line is said by its amount and destination; a
    // list by how many payments it is.)
    let lines = request.payments.len();
    let first = request.payments.first().cloned().unwrap_or_default();
    let to = match first.to.is_own() {
        true => format!("@{}", first.to.trustee),
        false => first.to.words(),
    };
    let in_future = |(each, total, days): &(String, String, String)| {
        format!(
            "up to {} {token} a payment, {} {token} in any {} days",
            each.trim(),
            total.trim(),
            days.trim()
        )
    };
    say(&result.map(|_| match (request.what.as_str(), allow, &set) {
        // (One row of the screen: the destination, which the Permissions
        // list has, gives way to the limits.)
        (api::what::PAYMENT, true, Some(set)) => format!(
            "Approved for {asker}: {} {token}; in future {}",
            first.amount,
            in_future(set)
        ),
        (_, true, Some(set)) => format!("{sender} may take payments: {}", in_future(set)),
        _ => match (request.what.as_str(), allow) {
            (api::what::PAYMENT, true) if lines > 1 => {
                format!("Approved for {asker}: all {lines} payments")
            }
            (api::what::PAYMENT, true) => {
                format!("Approved for {asker}: {} {token} to {to}", first.amount)
            }
            (api::what::PAYMENT, false) => format!("Declined: {asker} moves nothing"),
            (api::what::BALANCES, true) => format!("{sender} may see your balances"),
            (api::what::BALANCES, false) => format!("{sender} may not see your balances"),
            (_, true) => format!("{sender} may take payments"),
            (_, false) => format!("{sender} may not take payments"),
        },
    }));
    let _ = load_decisions().await;
    redraw();
}

// ---------------------------------------------------------------------
// Keys: what they change in the view, and what they ask of the plugin

/// The key a row's action is done by: the first letter of what its button
/// says that no action before it took and that means nothing else here.
pub fn action_keys(actions: &[api::RowAction], reserved: &str) -> Vec<char> {
    let mut taken: Vec<char> = reserved.chars().collect();
    actions
        .iter()
        .map(|action| {
            let key = action
                .label
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_ascii_lowercase())
                .find(|c| !taken.contains(c))
                .unwrap_or('?');
            taken.push(key);
            key
        })
        .collect()
}

/// The keys that mean something else where rows have actions.
pub const RESERVED: &str = "qjk";
/// And on a token's screen, whose own keys these are (send, deposit,
/// withdraw, burn, accept, ask, reject, its facts).
pub const TOKEN_RESERVED: &str = "qsdwbakri";

fn act_of(action: &api::RowAction) -> Act {
    if action.form {
        Act::Form(action.draft.clone())
    } else {
        Act::Place(action.draft.clone())
    }
}

impl Wallet {
    /// The rows of the token that is open, in the order they are drawn
    /// and stepped through: the user's own (the balance, then its
    /// sub-accounts; the balance alone where there is none), what is held
    /// for the user, what the user holds for others.
    pub fn token_rows(&self) -> Vec<&api::GroupRow> {
        let Some(groups) = &self.groups else {
            return Vec::new();
        };
        let own: Vec<&api::GroupRow> = if groups.yours.rows.is_empty() {
            vec![&groups.balance]
        } else {
            groups.yours.rows.iter().collect()
        };
        own.into_iter()
            .chain(&groups.held_for_you.rows)
            .chain(&groups.held_by_you.rows)
            .collect()
    }

    /// The row the selection is on, where rows have actions: its actions
    /// (on a token's screen: what its terms let the user do, then what
    /// is a step away), and the keys that mean something else there.
    pub fn actions(&self) -> (Vec<api::RowAction>, &'static str) {
        match (&self.mode, self.tab) {
            (Mode::Token(_), _) => {
                let row = self.token_rows().get(self.group_selected).copied();
                (
                    row.map_or_else(Vec::new, |r| {
                        r.actions.iter().chain(&r.more).cloned().collect()
                    }),
                    TOKEN_RESERVED,
                )
            }
            (Mode::Normal, Tab::Waiting) => (
                self.waiting
                    .current()
                    .map_or_else(Vec::new, |r| r.shown.actions.clone()),
                RESERVED,
            ),
            // (On Sub-accounts the keys are the screen's own: d, w, m, r.)
            (Mode::Normal, Tab::Subs) => (
                self.sub()
                    .map_or_else(Vec::new, |r| r.shown.actions.clone()),
                RESERVED,
            ),
            _ => (Vec::new(), RESERVED),
        }
    }

    fn step(&mut self, by: isize) -> bool {
        match self.tab {
            Tab::Balances => self.tokens.step(by),
            Tab::Waiting => self.waiting.step(by),
            Tab::Activity => self.activity.step(by),
            Tab::Requests => self.requests.step(by),
            Tab::Issuer => self.owned.step(by),
            Tab::Permissions => self.permissions.step(by),
            Tab::Subs => {
                let last = self.subs().len().saturating_sub(1) as isize;
                self.sub_selected =
                    (self.sub_selected as isize + by).clamp(0, last.max(0)) as usize;
                self.accounts.info.has_next_page && !self.accounts.loading
            }
        }
    }

    fn refuse(&mut self, why: &str) -> Act {
        self.failed = true;
        self.message = why.to_string();
        self.message_names.clear();
        Act::Nothing
    }

    /// A key on a text field. `true`: it was the field's.
    fn typed(text: &mut String, key: &Key) -> bool {
        match key.code.as_str() {
            "Backspace" => {
                text.pop();
                true
            }
            c if c.chars().count() == 1 && !key.ctrl => {
                text.push_str(c);
                true
            }
            _ => false,
        }
    }

    fn on_key(&mut self, key: &Key) -> Act {
        let code = key.code.as_str();
        match &mut self.mode {
            Mode::Form(ticket) => {
                if ticket.form.fields.is_empty() {
                    // Nothing to fill in: Enter does it, Esc does not.
                    return match code {
                        "Enter" => Act::Submit,
                        "Esc" => {
                            self.mode = Mode::Normal;
                            Act::Nothing
                        }
                        _ => Act::Nothing,
                    };
                }
                let last = ticket.form.fields.len() - 1;
                // What a link asked for is not typed over: the keys go to
                // the fields that are the user's, and where there is none
                // Enter does it and Esc does not.
                let (next, before) = (ticket.free_from(1), ticket.free_from(-1));
                let locked = fixed(&ticket.form.fields[ticket.focus.min(last)]);
                let field = ticket.form.fields[ticket.focus.min(last)].name.clone();
                // Leaving the recipient's field of the send form: whose
                // account that is, if Profiles says.
                let recipient = (ticket.form.kind == api::draft::SEND && field == "account")
                    .then(|| ticket.draft.account.trim().to_string())
                    .filter(|to| !to.is_empty());
                match code {
                    "Esc" => {
                        self.mode = Mode::Normal;
                        Act::Nothing
                    }
                    "Tab" | "Down" | "BackTab" | "Up" => {
                        let Some(to) = (if matches!(code, "Tab" | "Down") {
                            next
                        } else {
                            before
                        }) else {
                            return Act::Nothing;
                        };
                        ticket.focus = to;
                        Act::Check(recipient)
                    }
                    "Enter" => match next.filter(|to| !locked && *to > ticket.focus) {
                        Some(to) => {
                            ticket.focus = to;
                            Act::Check(recipient)
                        }
                        None => Act::Submit,
                    },
                    _ if locked => Act::Nothing,
                    _ => {
                        let mut text = ticket.draft.get(&field).to_string();
                        if Self::typed(&mut text, key) {
                            ticket.draft.set(&field, text);
                        }
                        Act::Nothing
                    }
                }
            }
            Mode::Command(text) => {
                match code {
                    "Esc" => self.mode = Mode::Normal,
                    "Backspace" if text.is_empty() => self.mode = Mode::Normal,
                    "Enter" => {
                        let text = std::mem::take(text);
                        self.mode = Mode::Normal;
                        return Act::Line(text);
                    }
                    _ => {
                        Self::typed(text, key);
                    }
                }
                Act::Nothing
            }
            Mode::Asking(approval) => {
                let id = approval.request.id.clone();
                let payment = approval.request.what == api::what::PAYMENT;
                // What the user cannot cover is not approved (the plugin
                // refuses it): the key is not offered. A standing
                // permission is given on one payment, never on a list.
                let short = approval.request.payments.iter().any(|line| line.short);
                let single = approval.request.payments.len() == 1;
                let known = matches!(
                    approval.request.what.as_str(),
                    api::what::PAYMENT | api::what::PERMISSION | api::what::BALANCES
                );
                // The limits of "and in future", being set: three fields.
                if let Some(form) = &mut approval.limits {
                    let last = form.fields.len() - 1;
                    match code {
                        "Esc" => approval.limits = None,
                        "Tab" | "Down" => form.focus = (form.focus + 1) % (last + 1),
                        "BackTab" | "Up" => form.focus = (form.focus + last) % (last + 1),
                        "Enter" if form.focus < last => form.focus += 1,
                        "Enter" => {
                            let f = form.fields.clone();
                            return Act::DecideStanding(
                                id,
                                f[0].trim().to_string(),
                                f[1].trim().to_string(),
                                f[2].trim().to_string(),
                            );
                        }
                        _ => {
                            let focus = form.focus;
                            Self::typed(&mut form.fields[focus], key);
                        }
                    }
                    return Act::Nothing;
                }
                match code {
                    "a" if known && !short => Act::Decide(id, true),
                    "d" => Act::Decide(id, false),
                    // A payment, and whatever like it comes later: the
                    // limits are the user's to set, from what was proposed.
                    "f" if payment && single && !short => {
                        let amount = approval.request.payments[0].amount.clone();
                        let asked =
                            approval
                                .request
                                .standing
                                .clone()
                                .unwrap_or_else(|| api::Limits {
                                    each: amount.clone(),
                                    total: amount,
                                    days: 30,
                                });
                        approval.limits = Some(Limits {
                            fields: vec![asked.each, asked.total, asked.days.to_string()],
                            focus: 0,
                        });
                        Act::Nothing
                    }
                    _ => Act::Nothing,
                }
            }
            Mode::Token(token) => {
                let token = token.clone();
                let id = token.id;
                let of = move |kind: &str| api::Draft {
                    token: id,
                    ..api::Draft::of(kind)
                };
                let state = |state: &str| {
                    Act::Place(api::Draft {
                        option: state.to_string(),
                        ..of(api::draft::TOKEN_STATE)
                    })
                };
                // Its facts, over its balances: any of these keys puts them away.
                if self.facts {
                    if matches!(code, "Esc" | "Backspace" | "q" | "Enter" | "i") {
                        self.facts = false;
                    }
                    return Act::Nothing;
                }
                // What a keeper holds of it that the user can take back:
                // the row's own draft, opened as a form (the amount is the
                // user's to change).
                let held = self
                    .token_rows()
                    .iter()
                    .flat_map(|r| &r.actions)
                    .find(|a| {
                        a.draft.kind == api::draft::WITHDRAW
                            || (a.draft.kind == api::draft::BETWEEN
                                && a.draft.option == api::between::WITHDRAW)
                    })
                    .map(|a| a.draft.clone());
                // What the row the selection is on lets the user do, each
                // by the key the screen says.
                let (actions, reserved) = self.actions();
                let keys = action_keys(&actions, reserved);
                let act = match code {
                    "Esc" | "Backspace" | "q" | "Enter" => {
                        self.mode = Mode::Normal;
                        self.back = None;
                        return Act::Nothing;
                    }
                    "Down" | "Up" | "PageDown" | "PageUp" => {
                        let by: isize = match code {
                            "Down" => 1,
                            "Up" => -1,
                            "PageDown" => 10,
                            _ => -10,
                        };
                        let last = self.token_rows().len().saturating_sub(1) as isize;
                        self.group_selected =
                            (self.group_selected as isize + by).clamp(0, last) as usize;
                        return Act::Nothing;
                    }
                    "i" => {
                        self.facts = true;
                        return Act::Nothing;
                    }
                    "s" => Act::Form(of(api::draft::SEND)),
                    "d" => Act::Form(of(api::draft::DEPOSIT)),
                    "w" => Act::Form(held.unwrap_or_else(|| of(api::draft::WITHDRAW))),
                    "b" => Act::Form(of(api::draft::BURN)),
                    "a" => state(api::state::ACCEPT),
                    "k" => state(api::state::ASK),
                    "r" => state(api::state::REJECT),
                    _ => match keys.iter().position(|k| k.to_string() == code) {
                        Some(at) => act_of(&actions[at]),
                        None => return Act::Nothing,
                    },
                };
                // A form takes the screen: the token's comes back after it.
                if matches!(act, Act::Form(_)) {
                    self.back = Some(token);
                }
                act
            }
            Mode::Normal => {
                let at = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
                match code {
                    // The top level: Esc leaves the app (the client then
                    // shows the landing page), as q does.
                    "q" | "Esc" => return Act::Quit,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" => {
                        return Act::Show(TABS[code.parse::<usize>().unwrap() - 1])
                    }
                    "Tab" | "Right" => return Act::Show(TABS[(at + 1) % TABS.len()]),
                    "BackTab" | "Left" => {
                        return Act::Show(TABS[(at + TABS.len() - 1) % TABS.len()])
                    }
                    "Down" | "j" => return self.moved(1),
                    "Up" | "k" => return self.moved(-1),
                    "PageDown" => return self.moved(10),
                    "PageUp" => return self.moved(-10),
                    ":" => {
                        self.mode = Mode::Command(String::new());
                        return Act::Nothing;
                    }
                    _ => {}
                }
                if code == "s" {
                    // Send, of the token the selection is on.
                    let token = match self.tab {
                        Tab::Balances => self.tokens.current().map_or(0, |r| r.token.id),
                        _ => 0,
                    };
                    return Act::Form(api::Draft {
                        token,
                        ..api::Draft::of(api::draft::SEND)
                    });
                }
                match self.tab {
                    Tab::Balances if code == "Enter" => match self.tokens.current() {
                        Some(row) => Act::Details(row.token.id),
                        None => Act::Nothing,
                    },
                    Tab::Waiting if matches!(code, "a" | "d" | "c") => {
                        let kind = match code {
                            "a" => api::draft::ACCEPT,
                            "d" => api::draft::DECLINE,
                            _ => api::draft::CANCEL,
                        };
                        match self.waiting.current().cloned() {
                            Some(row) => {
                                match row.shown.actions.iter().find(|a| a.draft.kind == kind) {
                                    Some(action) => act_of(action),
                                    None if row.transfer.incoming => self.refuse(
                                        "This one waits for you: a accepts it, d declines it",
                                    ),
                                    None => self.refuse("You sent this one: c takes it back"),
                                }
                            }
                            None => Act::Nothing,
                        }
                    }
                    Tab::Issuer => self.issuer_key(code),
                    Tab::Subs => {
                        let current = self.sub().cloned();
                        let of = |kind: &str, row: &api::AccountRow| api::Draft {
                            token: row.token.id,
                            name: row.address.name.clone(),
                            ..api::Draft::of(kind)
                        };
                        let named = |row: &api::AccountRow| !row.address.name.is_empty();
                        // One called by its number (its tag is no name's
                        // code) is put into and taken out of by its row's
                        // own action, which goes by its address.
                        let by_row = |label: &str, row: &api::AccountRow| {
                            row.shown
                                .actions
                                .iter()
                                .find(|a| a.label == label)
                                .map(|a| a.draft.clone())
                        };
                        match (code, current) {
                            ("n", _) => Act::Form(api::Draft::of(api::draft::NEW_ACCOUNT)),
                            ("d", Some(row)) if named(&row) => {
                                Act::Form(of(api::draft::PUT_IN, &row))
                            }
                            ("w", Some(row)) if named(&row) => {
                                Act::Form(of(api::draft::TAKE_OUT, &row))
                            }
                            ("m", Some(row)) if named(&row) => {
                                Act::Form(of(api::draft::MOVE, &row))
                            }
                            ("d", Some(row)) => match by_row("Put in", &row) {
                                Some(draft) => Act::Form(draft),
                                None => self.refuse("Nothing can be put into this one now"),
                            },
                            ("w", Some(row)) => match by_row("Take out", &row) {
                                Some(draft) => Act::Form(draft),
                                None => self.refuse("There is nothing in it to take out"),
                            },
                            ("m", Some(_)) => self.refuse(
                                "It is called by a number, not a name: take it out (w) into your balance, then put that where you want it",
                            ),
                            ("d" | "w" | "m", None) => {
                                self.refuse("You have no sub-account yet: n makes one")
                            }
                            _ => Act::Nothing,
                        }
                    }
                    Tab::Permissions => match code {
                        "a" => Act::Form(api::Draft::of(api::draft::ALLOW)),
                        "r" => {
                            // A request that waited (it could not be
                            // presented when it was made): decide it now.
                            match self.asked.first() {
                                Some(asking) => Act::Open(asking.id.clone()),
                                None => Act::Nothing,
                            }
                        }
                        "x" => match self.permissions.current() {
                            Some(api::StandingPermission {
                                app,
                                token_id,
                                to: Some(to),
                                ..
                            }) => Act::Place(api::Draft {
                                account: app.clone(),
                                token: *token_id,
                                to: to.clone(),
                                ..api::Draft::of(api::draft::REVOKE_PAYMENT)
                            }),
                            Some(p) => Act::Place(api::Draft {
                                account: p.app.clone(),
                                token: p.token_id,
                                ..api::Draft::of(api::draft::REVOKE)
                            }),
                            None => Act::Nothing,
                        },
                        _ => Act::Nothing,
                    },
                    _ => Act::Nothing,
                }
            }
        }
    }

    fn issuer_key(&mut self, code: &str) -> Act {
        if code == "n" {
            return Act::Form(api::Draft::of(api::draft::CREATE));
        }
        let Some(owned) = self.owned.current().cloned() else {
            return if matches!(
                code,
                "m" | "r" | "t" | "z" | "v" | "f" | "i" | "x" | "y" | "e" | "u"
            ) {
                self.refuse("You issue no token yet: n makes one")
            } else {
                Act::Nothing
            };
        };
        let of = |kind: &str| api::Draft {
            token: owned.id,
            ..api::Draft::of(kind)
        };
        match code {
            "m" => Act::Form(of(api::draft::MINT)),
            // The issuer's transfer out of any address: destroyed, or
            // into its own balance; and freezing an address.
            "r" => Act::Form(api::Draft {
                option: "destroy".to_string(),
                ..of(api::draft::TAKE)
            }),
            "t" => Act::Form(api::Draft {
                option: "keep".to_string(),
                ..of(api::draft::TAKE)
            }),
            "z" => Act::Form(api::Draft {
                option: "on".to_string(),
                ..of(api::draft::FREEZE)
            }),
            "v" => Act::Form(api::Draft {
                option: "off".to_string(),
                ..of(api::draft::FREEZE)
            }),
            // A right given up is given up for good: there is nothing to
            // turn off, and nothing is asked.
            "f" if owned.unrecallable => {
                self.refuse("This token cannot be taken back any more: that was given up for good")
            }
            "f" => Act::Place(api::Draft {
                option: api::flag::UNRECALLABLE.to_string(),
                second: "on".to_string(),
                ..of(api::draft::FLAG)
            }),
            "i" => Act::Form(of(api::draft::ICON)),
            "x" => Act::Place(of(api::draft::REMOVE_ICON)),
            _ => Act::Nothing,
        }
    }

    fn moved(&mut self, by: isize) -> Act {
        if self.step(by) {
            Act::More
        } else {
            Act::Nothing
        }
    }

    fn hint(&self) -> &'static str {
        match (&self.mode, self.tab) {
            (Mode::Form(_), _) => "Tab next field   Enter next, and on the last field: do it   Esc cancel",
            (Mode::Command(_), _) => "Enter run   Esc cancel",
            (Mode::Asking(approval), _) if approval.limits.is_some() => "Tab next field   Enter on the last field: approve with these limits   Esc back",
            (Mode::Asking(approval), _) if approval.request.payments.iter().any(|line| line.short) => "d decline",
            (Mode::Asking(approval), _) if approval.request.payments.len() > 1 => "a approve all   d decline",
            (Mode::Asking(approval), _) if approval.request.what == api::what::PAYMENT => "a approve once   f approve and allow in future   d decline",
            (Mode::Asking(_), _) => "a allow   d decline",
            (Mode::Token(_), _) if self.facts => "Esc back to its balances",
            (Mode::Token(_), _) => "↑↓ rows (a row's keys are on the line below)   s send  d deposit  w withdraw  b burn  a accept deposits  k ask first  r reject  i facts  Esc back",
            (_, Tab::Balances) => "1-7 screens   ↑↓ move   Enter token   s send   : command   q quit",
            (_, Tab::Waiting) => "1-7 screens   ↑↓ move   a accept   d decline   c take back   q quit",
            (_, Tab::Activity) => "1-7 screens   ↑↓ move (more is loaded as you go)   s send   : command   q quit",
            (_, Tab::Issuer) => "n new  m mint  r take+destroy  t take  z freeze  v unfreeze  f give up taking back  i icon  x no icon  o own",
            (_, Tab::Subs) => "1-7 screens   ↑↓ move   n new   d put in   w take out   m move to another   Esc leave",
            (_, Tab::Permissions) => "1-7 screens   ↑↓ move   a allow an app   x take it back   r decide a request   q quit",
            _ => "1-7 screens   ↑↓ move (more is loaded as you go)   s send   : command   q quit",
        }
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|w| match &mut w.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                w.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(with(|w| w.hint()).to_string());
            // The first screen: the summary and the first page of balances.
            let result = async {
                load_summary().await?;
                load_home().await?;
                load_balances().await?;
                load_decisions().await
            }
            .await;
            if let Err(error) = result {
                say(&Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, request: String) -> Result<()> {
        // The client brought this view to the front for a request of
        // another app's: what it is, the plugin recorded when it was asked.
        open_request(request).await;
        term::client().hint(with(|w| w.hint()).to_string());
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        // A row pointed at (a hit region's word): the press on that row.
        if let Some(row) = key
            .code
            .strip_prefix("row:")
            .and_then(|row| row.parse::<u16>().ok())
        {
            return self
                .mouse(Mouse {
                    kind: "down".to_string(),
                    x: 0,
                    y: row.saturating_add(draw::FIRST_ROW),
                })
                .await;
        }
        // While a form is asked of the plugin, what is typed waits for it.
        if with(|w| {
            let wait = w.opening || w.draining;
            if wait {
                w.typed_ahead.push_back(key.clone());
            }
            wait
        }) {
            return Ok(());
        }
        let act = with(|w| {
            let act = w.on_key(&key);
            w.opening = opens(&act);
            act
        });
        run(act).await;
        term::client().hint(with(|w| w.hint()).to_string());
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        let act = with(|w| match mouse.kind.as_str() {
            "scroll-down" => w.moved(1),
            "scroll-up" => w.moved(-1),
            "down" if mouse.y == 0 => match draw::tab_at(w, mouse.x) {
                Some(tab) => Act::Show(tab),
                None => Act::Nothing,
            },
            "down" if mouse.y >= draw::FIRST_ROW && matches!(w.mode, Mode::Normal) => {
                // A click on a row of the list selects it; on the row that
                // is selected already, it opens it (a token's details).
                let row = (mouse.y - draw::FIRST_ROW) as usize;
                let pick = |selected: &mut usize, len: usize| -> bool {
                    if row >= len {
                        return false;
                    }
                    let again = *selected == row;
                    *selected = row;
                    again
                };
                match w.tab {
                    Tab::Balances => {
                        let len = w.tokens.rows.len();
                        if pick(&mut w.tokens.selected, len) {
                            return match w.tokens.current() {
                                Some(row) => Act::Details(row.token.id),
                                None => Act::Nothing,
                            };
                        }
                    }
                    Tab::Waiting => {
                        let len = w.waiting.rows.len();
                        pick(&mut w.waiting.selected, len);
                    }
                    Tab::Activity => {
                        let len = w.activity.rows.len();
                        pick(&mut w.activity.selected, len);
                    }
                    Tab::Requests => {
                        let len = w.requests.rows.len();
                        pick(&mut w.requests.selected, len);
                    }
                    Tab::Issuer => {
                        let len = w.owned.rows.len();
                        pick(&mut w.owned.selected, len);
                    }
                    Tab::Permissions => {
                        let len = w.permissions.rows.len();
                        pick(&mut w.permissions.selected, len);
                    }
                    Tab::Subs => {
                        let len = w.subs().len();
                        pick(&mut w.sub_selected, len);
                    }
                }
                Act::Nothing
            }
            _ => Act::Nothing,
        });
        run(act).await;
        term::client().hint(with(|w| w.hint()).to_string());
        Ok(())
    }
}

/// Something of the token that is open changed: its groups are read again
/// (they are read at a block and are not kept current by the plugin).
async fn token_changed_under() -> Result<()> {
    if with(|w| matches!(w.mode, Mode::Token(_))) {
        load_of_token().await?;
        redraw();
    }
    Ok(())
}

// What the plugin says changed. The view reads again what it shows of it;
// it never computes what the plugin holds, nor folds an event into a list.
impl EventsHandler for View {
    async fn synced(&self, _block: u32) -> Result<()> {
        load_summary().await?;
        load_home().await?;
        // What could not be read before (the wallet's first answer had
        // failed) is read now.
        let tab = with(|w| w.tab);
        if !with(|w| w.loaded(tab)) {
            if load(tab).await.is_ok() {
                with(|w| {
                    if w.failed {
                        w.failed = false;
                        w.message.clear();
                    }
                });
            }
        }
        redraw();
        Ok(())
    }

    async fn stale(&self, _reason: String) -> Result<()> {
        // The summary says so; reads still answer from what is held.
        load_summary().await?;
        load_home().await?;
        redraw();
        Ok(())
    }

    async fn answered(&self, _block: u32, _reason: String) -> Result<()> {
        load_summary().await?;
        load_home().await?;
        redraw();
        Ok(())
    }

    async fn balance_changed(&self, _balance: api::BalanceLine) -> Result<()> {
        changed(Tab::Balances).await?;
        changed(Tab::Subs).await?;
        token_changed_under().await
    }

    async fn escrow_changed(&self, _token_id: u32) -> Result<()> {
        changed(Tab::Waiting).await?;
        changed(Tab::Balances).await?;
        changed(Tab::Subs).await?;
        token_changed_under().await
    }

    async fn token_changed(&self, token: api::TokenInfo) -> Result<()> {
        with(|w| {
            if let Mode::Token(shown) = &mut w.mode {
                if shown.id == token.id {
                    *shown = token.clone();
                }
            }
        });
        changed(Tab::Balances).await?;
        redraw();
        Ok(())
    }

    async fn request_changed(&self, _request: api::Request) -> Result<()> {
        changed(Tab::Requests).await?;
        load_summary().await?;
        redraw();
        Ok(())
    }

    async fn issued_changed(&self) -> Result<()> {
        changed(Tab::Issuer).await
    }

    async fn history_changed(&self, _since: u32, _moves: u32) -> Result<()> {
        // The plugin's history answers no older than its tables: a page
        // read now has the movement.
        changed(Tab::Activity).await
    }

    async fn permission_changed(&self, _app: String, _token_id: u32) -> Result<()> {
        changed(Tab::Permissions).await
    }

    async fn decisions_changed(&self) -> Result<()> {
        // A request this screen shows that is no longer waiting was
        // decided elsewhere (another terminal, a browser's tab), withdrawn
        // by its asker, or ran out of time: the screen says so and is left.
        let shown = with(|w| match &w.mode {
            Mode::Asking(approval) => Some(approval.request.id.clone()),
            _ => None,
        });
        if let Some(id) = shown {
            let what = match plugin().request(id).await {
                Ok(request) if request.state == api::request_state::PENDING => None,
                Ok(_) => Some("That request was decided elsewhere."),
                Err(error) if api::is_no_request(&error) => Some(
                    "That request is no longer waiting: it was withdrawn, or its time ran out.",
                ),
                Err(error) => return Err(error),
            };
            if let Some(what) = what {
                with(|w| w.mode = Mode::Normal);
                say(&Ok(what.to_string()));
                term::client().hint(with(|w| w.hint()).to_string());
            }
        }
        load_decisions().await?;
        redraw();
        Ok(())
    }

    async fn liveness_changed(&self, liveness: api::Liveness) -> Result<()> {
        // The plugin's line, as it is: put where the last one was.
        with(|w| {
            if let Some(home) = &mut w.home {
                home.liveness = liveness;
            }
        });
        redraw();
        Ok(())
    }

    async fn notice(&self, _text: String) -> Result<()> {
        // For the client's frame when this app is in the background; in
        // front, the screens say it.
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            api::events::api_dispatch(&View, &m.method, &m.body).await
        }
    },
}
