//! The token wallet on a terminal: `tokens2`'s `/cli.view.wasm`.
//!
//! A view holds no logic. It shows pages of what its app's client plugin
//! holds, asks for the next page when a list is scrolled, and turns keys
//! into the plugin's commands. When the plugin says something changed it
//! READS AGAIN what it shows (`Watcher`: one call in flight, the newest
//! answer wins); it never folds an event into a list itself. It draws with
//! `ratatui` into a frame the client puts on the screen; it cannot draw
//! outside its region, and it never asks the user a question: what crosses
//! apps, and the vault's passphrase, are the client's to ask.
//!
//! Screens: Balances (live), a token's details (send, deposit, withdraw,
//! burn), Waiting (accept, decline, take back), Activity (paged history),
//! Requests (what was asked and what became of it), Issuer (the tokens the
//! user owns: create, mint, recall, flag, icon, symbol), Permissions (what
//! apps may take without asking). Every command is also a line
//! (`:send bob 5 psi`); a form is a guided way to write one.

mod draw;

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Connection, Page, PageInfo, Remote, Result, Watcher};
use std::cell::RefCell;
use tokens2_client_api::{self as api, events::ApiHandler as EventsHandler};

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

pub const TABS: [Tab; 7] = [Tab::Balances, Tab::Waiting, Tab::Activity, Tab::Requests, Tab::Issuer, Tab::Permissions, Tab::Subs];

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
        List { rows: Vec::new(), info: PageInfo::default(), selected: 0, loaded: false, loading: false }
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

/// A form: a guided way to write a command line. Its fields, in order, are
/// the words after `command`; the last may hold spaces (a memo).
#[derive(Default, Clone)]
pub struct Form {
    pub title: String,
    pub labels: Vec<&'static str>,
    pub fields: Vec<String>,
    pub focus: usize,
    pub command: &'static str,
    pub note: &'static str,
}

impl Form {
    fn new(title: &str, command: &'static str, labels: &[&'static str], note: &'static str) -> Form {
        Form {
            title: title.to_string(),
            labels: labels.to_vec(),
            fields: vec![String::new(); labels.len()],
            focus: 0,
            command,
            note,
        }
    }
    fn with(mut self, field: usize, value: impl Into<String>) -> Form {
        self.fields[field] = value.into();
        // Start at the first field that is still to be filled.
        self.focus = self.fields.iter().position(|f| f.is_empty()).unwrap_or(0);
        self
    }
    /// The command line it stands for: an empty field is `-`, except the
    /// last, which is left out.
    fn line(&self) -> String {
        let mut words = vec![self.command.to_string()];
        let last = self.fields.len().saturating_sub(1);
        for (i, field) in self.fields.iter().enumerate() {
            let field = field.trim();
            if field.is_empty() && i == last {
                continue;
            }
            words.push(if field.is_empty() { "-".to_string() } else { field.to_string() });
        }
        words.join(" ")
    }
}

pub enum Mode {
    Normal,
    Form(Form),
    Command(String),
    /// A token's details.
    Token(api::TokenInfo),
    /// Something shown first (a price), and the command Enter then runs.
    Confirm { title: String, text: Vec<String>, line: String },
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
    /// The token's label ("PSI", "#7").
    pub token: String,
    /// The limits of a standing permission, being set: each, total, days.
    pub limits: Option<Form>,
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
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

pub struct Wallet {
    screen: Option<Screen>,
    pub tab: Tab,
    pub mode: Mode,
    pub summary: Option<api::Summary>,
    pub balances: List<api::BalanceLine>,
    pub waiting: List<api::PendingTransfer>,
    pub activity: List<api::Activity>,
    pub activity_block: u32,
    pub requests: List<api::Request>,
    pub owned: List<api::OwnedToken>,
    /// The user's symbols that are on no token (the first page).
    pub symbols: Vec<api::HeldSymbol>,
    pub permissions: List<api::StandingPermission>,
    /// What other apps asked that waits for the user's decision.
    pub asked: Vec<api::Asking>,
    /// The user's own sub-accounts.
    pub subs: List<api::SubAccount>,
    /// What others hold for the user (for a token's details).
    pub held: List<api::Held>,
    /// The display names of the accounts shown, as Profiles gave them
    /// through the wallet's plugin ("": it has none). What a view holds
    /// to draw with; asked for an account at a time, as accounts are shown.
    pub names: std::collections::BTreeMap<String, String>,
    /// The user did not let the wallet read profiles: not asked for again
    /// in this run of the view.
    names_refused: bool,
    /// What the last command came to, or what is going on.
    pub message: String,
    pub failed: bool,
    pub busy: bool,
}

thread_local! {
    static WALLET: RefCell<Wallet> = RefCell::new(Wallet {
        screen: None,
        tab: Tab::Balances,
        mode: Mode::Normal,
        summary: None,
        balances: List::default(),
        waiting: List::default(),
        activity: List::default(),
        activity_block: 0,
        requests: List::default(),
        owned: List::default(),
        symbols: Vec::new(),
        permissions: List::default(),
        asked: Vec::new(),
        subs: List::default(),
        held: List::default(),
        names: std::collections::BTreeMap::new(),
        names_refused: false,
        message: String::new(),
        failed: false,
        busy: false,
    });
    // One read in flight for each thing shown; the newest answer wins.
    static SUMMARY: Watcher = Watcher::new();
    static BALANCES: Watcher = Watcher::new();
    static WAITING: Watcher = Watcher::new();
    static ACTIVITY: Watcher = Watcher::new();
    static REQUESTS: Watcher = Watcher::new();
    static OWNED: Watcher = Watcher::new();
    static PERMISSIONS: Watcher = Watcher::new();
    static HELD: Watcher = Watcher::new();
    static NAMES: Watcher = Watcher::new();
    static DECISIONS: Watcher = Watcher::new();
    static SUBS: Watcher = Watcher::new();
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
        pcp::kind::UNKNOWN_OUTCOME => {
            format!("No word came back ({}): it may still have happened. See Requests and your balance.", error.text())
        }
        pcp::kind::CHAIN => format!("The chain refused it: {}", error.text()),
        pcp::kind::KEY_REPLACED => "This account's key was replaced: sign in again (the sign-in screen is coming up).".to_string(),
        pcp::kind::INSTANCE_ENDED => "The wallet was started again: ask once more.".to_string(),
        pcp::kind::OUT_OF_FUEL => format!("Out of fuel: {}. Buy fuel (or turn auto-fill on) in the network's resource app.", error.text()),
        pcp::kind::REFUSED => format!("The network did not answer the wallet's question: {}. It is asked again shortly.", error.text()),
        _ => error.text().to_string(),
    }
}

fn say(result: &Result<String>) {
    with(|w| {
        w.busy = false;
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

impl Wallet {
    /// How many rows a list has room for: what a page is sized by.
    fn page_size(&self) -> u32 {
        let rows = self.screen.as_ref().map_or(24, |s| s.size().1);
        (rows.saturating_sub(5) as u32).clamp(5, pcp::page::MAX_PAGE)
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

reader!(load_balances, BALANCES, balances, |page| plugin().balances(page));
reader!(load_waiting, WAITING, waiting, |page| plugin().waiting(page));
reader!(load_requests, REQUESTS, requests, |page| plugin().requests(page));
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
                let to = plugin().payment_permissions(Page::first(pcp::page::MAX_PAGE)).await?;
                with(|w| w.permissions.rows.extend(to.edges.into_iter().map(|e| e.node)));
            }
            Ok(())
        })
        .await
}
reader!(load_held, HELD, held, |page| plugin().held_for_me(page));
reader!(load_subs, SUBS, subs, |page| plugin().sub_accounts(page));

async fn load_activity() -> Result<()> {
    let watcher = ACTIVITY.with(Watcher::clone);
    watcher
        .run(|| async {
            let page = with(|w| {
                let size = w.page_size();
                w.activity.again(size)
            });
            let rows = plugin().history(0, page).await?;
            with(|w| {
                w.activity_block = rows.block;
                w.activity.set(rows);
            });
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
            let rows = plugin().owned_tokens(page).await?;
            with(|w| w.owned.set(rows));
            // The symbols that could be put on one. Another app's word
            // (symbol's plugin, through the wallet's): shown if it comes.
            if let Ok(symbols) = plugin().symbols(Page::first(20)).await {
                with(|w| w.symbols = symbols.edges.into_iter().map(|e| e.node).collect());
            }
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
                    let me = w.summary.as_ref().map(|s| s.user.clone()).unwrap_or_default();
                    let shown = w
                        .waiting
                        .rows
                        .iter()
                        .flat_map(|t| [t.creditor.clone(), t.debitor.clone()])
                        .chain(w.activity.rows.iter().flat_map(|a| [a.from_holder.clone(), a.to_holder.clone()]));
                    let mut wanted = shown.filter(|account| !account.is_empty() && *account != me && !w.names.contains_key(account));
                    wanted.next()
                });
                let Some(account) = next else { return Ok(()) };
                match plugin().profile_of(account.clone()).await {
                    Ok(person) => {
                        with(|w| w.names.insert(account, person.map(|p| p.display_name).unwrap_or_default()));
                        redraw();
                    }
                    // Declined, or left undecided (the user came back
                    // from Profiles without answering): the plain names,
                    // and Profiles is not brought up again in this run.
                    Err(error) if matches!(error.kind(), pcp::kind::DECLINED | pcp::kind::NEEDS_USER) => {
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
        Tab::Subs => load_subs().await,
    }
}

impl Wallet {
    fn loaded(&self, tab: Tab) -> bool {
        match tab {
            Tab::Balances => self.balances.loaded,
            Tab::Waiting => self.waiting.loaded,
            Tab::Activity => self.activity.loaded,
            Tab::Requests => self.requests.loaded,
            Tab::Issuer => self.owned.loaded,
            Tab::Permissions => self.permissions.loaded,
            Tab::Subs => self.subs.loaded,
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
        Tab::Balances => more!(balances, |page| plugin().balances(page)),
        Tab::Waiting => more!(waiting, |page| plugin().waiting(page)),
        Tab::Activity => more!(activity, |page| plugin().history(0, page)),
        Tab::Requests => more!(requests, |page| plugin().requests(page)),
        Tab::Issuer => more!(owned, |page| plugin().owned_tokens(page)),
        Tab::Permissions => more!(permissions, |page| plugin().permissions(page)),
        Tab::Subs => more!(subs, |page| plugin().sub_accounts(page)),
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
            let mut asked: Vec<api::Asking> = rows.edges.into_iter().map(|e| e.node).filter(|a| a.status == api::decision::WAITING).collect();
            // The oldest first (an id is random and says nothing of when):
            // of the same second, what moves tokens before what reads.
            let rank = |what: &str| match what {
                api::what::PAYMENT => 0,
                api::what::PERMISSION => 1,
                _ => 2,
            };
            asked.sort_by(|a, b| (a.asked_at, rank(&a.what), &a.id).cmp(&(b.asked_at, rank(&b.what), &b.id)));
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
    Line(String),
    Details(u32),
    /// The user's decision of another app's request.
    Decide(String, bool),
    /// The same, approved with a standing permission of these limits.
    DecideStanding(String, String, String, String),
    /// A request that waits, opened from the Permissions screen.
    Open(String),
    /// Whose name to show in the send form.
    Name(String),
}

async fn token_named(name: &str) -> Result<api::TokenInfo> {
    plugin().find_token(name.to_string()).await?.ok_or_else(|| pcp::Error::new(format!("there is no token {name}")))
}

fn sent(what: &str, receipt: &api::Receipt) -> String {
    let short: String = receipt.transaction.chars().take(12).collect();
    // The block the transaction is in: what it changed shows here when
    // that block's events have come (a moment later), not before.
    match receipt.block {
        Some(block) => format!("{what}  ·  transaction {short}…  ·  in block {block}"),
        None => format!("{what}  ·  transaction {short}…"),
    }
}

/// `-` stands for an empty word.
fn word(text: &str) -> String {
    if text == "-" {
        String::new()
    } else {
        text.to_string()
    }
}

fn kind_of(text: &str) -> Result<u8> {
    word(text).parse().map_err(|_| pcp::Error::new("an escrow's type is a number (0 for none)"))
}

const HELP: &str = "send <to> <amount> <token> [memo] · burn <amount> <token> · deposit <amount> <token> <custodian> <type> [memo] · \
depositfor <amount> <token> <custodian> <beneficiary> <type> [memo] · withdraw <amount> <token> <custodian> <type> [tag] · \
accept|ask|reject <token> · watch|unwatch <token> · token <token> · create <decimals> <at most> · mint <amount> <token> [memo] · \
recall <amount> <token> <from> [memo] · flag <token> unrecallable on|off · icon <token> <file> · noicon <token> · own <token> · \
price <symbol> · buy <symbol> <token> [at most] · name <token> <symbol> · unname <token> · \
allow <app> <token> <each> <total> <days> · revoke <app> <token> · q";

/// Every command the wallet has, as a line.
async fn line(text: String) -> Result<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        ["q"] | ["quit"] => {
            term::client().quit();
            Ok(String::new())
        }
        ["send", to, amount, token, memo @ ..] => {
            let token = token_named(if *token == "-" { "1" } else { token }).await?;
            let receipt = plugin().send(token.id, to.to_string(), amount.to_string(), memo.join(" "), false).await?;
            Ok(sent(&format!("Sent {amount} {} to {to}", token.label()), &receipt))
        }
        ["burn", amount, token, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin().burn(token.id, amount.to_string(), memo.join(" ")).await?;
            Ok(sent(&format!("Burned {amount} {}", token.label()), &receipt))
        }
        ["deposit", amount, token, custodian, kind, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin().deposit(token.id, custodian.to_string(), kind_of(kind)?, amount.to_string(), memo.join(" ")).await?;
            Ok(sent(&format!("Deposited {amount} {} with {custodian}", token.label()), &receipt))
        }
        ["depositfor", amount, token, custodian, beneficiary, kind, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin()
                .deposit_for(token.id, custodian.to_string(), beneficiary.to_string(), kind_of(kind)?, amount.to_string(), memo.join(" "))
                .await?;
            Ok(sent(&format!("Deposited {amount} {} with {custodian} for {beneficiary}", token.label()), &receipt))
        }
        ["withdraw", amount, token, custodian, kind, tag @ ..] => {
            let token = token_named(token).await?;
            let tag = tag.first().map(|t| word(t)).unwrap_or_default();
            let receipt = plugin().withdraw(token.id, custodian.to_string(), kind_of(kind)?, tag, amount.to_string()).await?;
            Ok(sent(&format!("Withdrew {amount} {} from {custodian}", token.label()), &receipt))
        }
        [state @ ("accept" | "ask" | "reject"), token] => {
            let token = token_named(token).await?;
            let receipt = plugin().set_token_state(token.id, state.to_string()).await?;
            Ok(sent(&format!("Deposits of {}: {state}", token.label()), &receipt))
        }
        [watch @ ("watch" | "unwatch"), token] => {
            let token = token_named(token).await?;
            plugin().watch(token.id, *watch == "watch").await?;
            Ok(format!("{} {}", if *watch == "watch" { "Watching" } else { "No longer watching" }, token.label()))
        }
        ["token", token] => {
            let token = token_named(token).await?;
            with(|w| w.mode = Mode::Token(token));
            Ok(String::new())
        }
        // ---- the issuer's ----
        ["create", decimals, most] => {
            let precision: u8 = decimals.parse().map_err(|_| pcp::Error::new("decimals: a number from 0 to 8"))?;
            let receipt = plugin().create(precision, most.to_string()).await?;
            Ok(sent(&format!("Created a token with {precision} decimals, at most {most}"), &receipt))
        }
        ["mint", amount, token, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin().mint(token.id, amount.to_string(), memo.join(" ")).await?;
            Ok(sent(&format!("Minted {amount} {}", token.label()), &receipt))
        }
        ["recall", amount, token, from, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin().recall(token.id, from.to_string(), amount.to_string(), memo.join(" ")).await?;
            Ok(sent(&format!("Recalled {amount} {} from {from}", token.label()), &receipt))
        }
        ["flag", token, flag, on @ ("on" | "off")] => {
            let token = token_named(token).await?;
            let receipt = plugin().set_flag(token.id, flag.to_string(), *on == "on").await?;
            Ok(sent(&format!("{} is {}{flag}", token.label(), if *on == "on" { "" } else { "no longer " }), &receipt))
        }
        ["icon", token, path @ ..] if !path.is_empty() => {
            let token = token_named(token).await?;
            let path = path.join(" ");
            // The file is the client's to read: the user named it.
            let image = term::ask_client().file(path.clone()).await?;
            let lower = path.to_ascii_lowercase();
            let mime = match lower.rsplit('.').next() {
                Some("png") => "image/png",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                _ => return Err(pcp::Error::new("an icon is a .png, .jpg or .webp file")),
            };
            let bytes = image.len();
            let receipt = plugin().set_icon(token.id, image, mime.to_string()).await?;
            Ok(sent(&format!("The icon of {} is {path} ({bytes} bytes)", token.label()), &receipt))
        }
        ["noicon", token] => {
            let token = token_named(token).await?;
            let receipt = plugin().remove_icon(token.id).await?;
            Ok(sent(&format!("{} has no icon", token.label()), &receipt))
        }
        ["own", token] => {
            let token = token_named(token).await?;
            let receipt = plugin().accept_ownership(token.id).await?;
            Ok(sent(&format!("You own {}", token.label()), &receipt))
        }
        // ---- symbols ----
        ["price", name] => {
            let price = plugin().symbol_price(name.to_string()).await?;
            Ok(price_words(&price))
        }
        ["buy", name, token] => {
            // The price first; Enter then buys for at most that.
            let token = token_named(token).await?;
            let price = plugin().symbol_price(name.to_string()).await?;
            if !price.for_sale {
                return Err(pcp::Error::new(price_words(&price)));
            }
            with(|w| {
                w.mode = Mode::Confirm {
                    title: format!(" Buy the symbol {} ", price.symbol.to_uppercase()),
                    text: vec![
                        format!("{} costs {} {} now.", price.symbol.to_uppercase(), price.price, price.token),
                        "The price moves with demand: you pay the price of the moment,".to_string(),
                        format!("and never more than {} {}.", price.price, price.token),
                        format!("It is put on your token {}.", token.label()),
                        String::new(),
                        "One transaction: the payment and the purchase, or neither.".to_string(),
                    ],
                    line: format!("buy {} {} {}", price.symbol, token.id, price.price),
                }
            });
            Ok(String::new())
        }
        ["buy", name, token, most] => {
            let token = token_named(token).await?;
            let receipt = plugin().buy_symbol(token.id, name.to_string(), most.to_string()).await?;
            Ok(sent(&format!("Bought the symbol {} for token #{}", name.to_uppercase(), token.id), &receipt))
        }
        ["name", token, symbol] => {
            let token = token_named(token).await?;
            let receipt = plugin().name_token(token.id, symbol.to_string()).await?;
            Ok(sent(&format!("Token #{} is now {}", token.id, symbol.to_uppercase()), &receipt))
        }
        ["unname", token] => {
            let token = token_named(token).await?;
            let receipt = plugin().unname_token(token.id).await?;
            Ok(sent(&format!("Token #{} has no symbol", token.id), &receipt))
        }
        // ---- sub-accounts: the user's own, under names ----
        ["sub", "new", name, token, amount, rest @ ..] => {
            let token = token_named(token).await?;
            let keep = matches!(rest.first().copied(), Some("y" | "yes" | "keep"));
            let receipt = plugin().create_sub_account(token.id, word(name), amount.to_string(), keep).await?;
            Ok(sent(&format!("The sub-account {} holds {amount} {}{}", word(name), token.label(), if keep { " (kept when empty)" } else { "" }), &receipt))
        }
        ["sub", "in", name, token, amount] => {
            let token = token_named(token).await?;
            let receipt = plugin().sub_deposit(token.id, word(name), amount.to_string()).await?;
            Ok(sent(&format!("Put {amount} {} into {}", token.label(), word(name)), &receipt))
        }
        ["sub", "out", name, token, amount] => {
            let token = token_named(token).await?;
            let receipt = plugin().sub_withdraw(token.id, word(name), amount.to_string()).await?;
            Ok(sent(&format!("Took {amount} {} out of {}", token.label(), word(name)), &receipt))
        }
        ["sub", "move", from, to, token, amount] => {
            let token = token_named(token).await?;
            let receipt = plugin().sub_move(token.id, word(from), word(to), amount.to_string()).await?;
            Ok(sent(&format!("Moved {amount} {} from {} to {}", token.label(), word(from), word(to)), &receipt))
        }
        ["sub", "name", name, token] => {
            let token = token_named(token).await?;
            match plugin().name_sub_account(token.id, word(name)).await? {
                true => Ok(format!("That is {}", word(name))),
                false => Err(pcp::Error::new(format!("no sub-account of yours of {} has the name {}", token.label(), word(name)))),
            }
        }
        ["offer", token, kind, settings] => {
            let token = token_named(token).await?;
            let kind: u8 = kind.parse().map_err(|_| pcp::Error::new("a type is a number from 16 to 255"))?;
            let settings = match *settings {
                "none" | "-" => None,
                bits => Some(bits.parse::<u8>().map_err(|_| pcp::Error::new("settings: a number (1 one-way, 2 auto-deposit, 4 third party, 8 keep at zero, 16 partial), or none"))?),
            };
            let receipt = plugin().set_offer(token.id, kind, settings).await?;
            Ok(sent(&format!("What you offer for type {kind} of {} is set", token.label()), &receipt))
        }

        // ---- standing permissions: on this device, no transaction ----
        ["allow", app, token, each, total, days] => {
            let token = token_named(token).await?;
            let days: u32 = days.parse().map_err(|_| pcp::Error::new("days: a number from 1 to 366"))?;
            plugin().allow(app.to_string(), token.id, each.to_string(), total.to_string(), days).await?;
            Ok(format!("{app} may take up to {each} {} a payment, {total} in any {days} days", token.label()))
        }
        ["revokepay", app, token, trustee, beneficiary, kind, tag] => {
            let token = token_named(token).await?;
            let to = api::Address { trustee: trustee.to_string(), beneficiary: beneficiary.to_string(), kind: kind_of(kind)?, tag: word(tag), name: String::new() };
            plugin().revoke_payment(app.to_string(), token.id, to.clone()).await?;
            Ok(format!("{app} may no longer pay {} to {} without asking", token.label(), api::Address { name: api::name_of_tag(&to.tag).unwrap_or_default(), ..to }.words()))
        }
        ["revoke", app, token] => {
            let token = token_named(token).await?;
            plugin().revoke(app.to_string(), token.id).await?;
            Ok(format!("{app} may no longer take {}", token.label()))
        }
        _ => Err(pcp::Error::new(format!("commands: {HELP}"))),
    }
}

fn price_words(price: &api::Price) -> String {
    let name = price.symbol.to_uppercase();
    if price.taken {
        format!("{name} is taken")
    } else if !price.for_sale {
        format!("symbols of {} letters are not for sale now", price.symbol.len())
    } else {
        format!("{name} costs {} {} now", price.price, price.token)
    }
}

async fn run(act: Act) {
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
            with(|w| {
                w.busy = true;
                w.failed = false;
                w.message = "Working…".to_string();
            });
            redraw();
            say(&line(text).await);
        }
        Act::Decide(id, allow) => decide(id, allow, None).await,
        Act::DecideStanding(id, each, total, days) => decide(id, true, Some((each, total, days))).await,
        Act::Open(id) => {
            open_request(id).await;
            redraw();
        }
        Act::Details(id) => {
            let result = plugin().token(id).await;
            match result {
                Ok(Some(token)) => {
                    with(|w| w.mode = Mode::Token(token));
                    redraw();
                    // What others hold of it for the user: for withdrawing.
                    let _ = load_held().await;
                    redraw();
                }
                Ok(None) => say(&Err(pcp::Error::new(format!("there is no token {id}")))),
                Err(error) => say(&Err(error)),
            }
        }
        Act::Name(account) => {
            redraw();
            if with(|w| !w.names_refused && !w.names.contains_key(&account)) {
                match plugin().profile_of(account.clone()).await {
                    Ok(person) => {
                        with(|w| w.names.insert(account, person.map(|p| p.display_name).unwrap_or_default()));
                    }
                    Err(error) if matches!(error.kind(), pcp::kind::DECLINED | pcp::kind::NEEDS_USER) => {
                        with(|w| w.names_refused = true)
                    }
                    Err(_) => {}
                }
            }
            redraw();
        }
    }
}

/// Shows the request `id` for the user's decision, from what the plugin
/// recorded; or says why there is nothing to decide.
async fn open_request(id: String) {
    match plugin().request(id).await {
        Ok(request) if request.state == api::request_state::PENDING => {
            // The token's name, for the amounts; a request without a token has none.
            let token = match request.token {
                0 => String::new(),
                id => plugin().token(id).await.ok().flatten().map(|t| t.label()).unwrap_or_else(|| format!("#{id}")),
            };
            with(|w| {
                w.mode = Mode::Asking(Box::new(Approval { request, token, limits: None }));
                w.message.clear();
                w.failed = false;
            });
        }
        Ok(_) => say(&Ok("That request was decided already.".to_string())),
        Err(error) if api::is_no_request(&error) => {
            say(&Ok("No such request waits here: it was decided, withdrawn, or ran out of time.".to_string()))
        }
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
    let (asker, sender) = (format!("@{}", request.asker), format!("@{}", request.sender));
    let to = match request.to.is_own() {
        true => format!("@{}", request.to.trustee),
        false => request.to.words(),
    };
    let in_future = |(each, total, days): &(String, String, String)| {
        format!("up to {} {token} a payment, {} {token} in any {} days", each.trim(), total.trim(), days.trim())
    };
    say(&result.map(|_| match (request.what.as_str(), allow, &set) {
        // (One row of the screen: the destination, which the Permissions
        // list has, gives way to the limits.)
        (api::what::PAYMENT, true, Some(set)) => format!("Approved for {asker}: {} {token}; in future {}", request.amount, in_future(set)),
        (_, true, Some(set)) => format!("{sender} may take payments: {}", in_future(set)),
        _ => match (request.what.as_str(), allow) {
        (api::what::PAYMENT, true) => format!("Approved for {asker}: {} {token} to {to}", request.amount),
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

const MEMO: &str = "Memo";

fn send_form(token: &str) -> Form {
    Form::new(" Send ", "send", &["To", "Amount", "Token", MEMO], "Tab next field   Enter on the last field sends").with(2, token)
}

impl Wallet {
    fn step(&mut self, by: isize) -> bool {
        match self.tab {
            Tab::Balances => self.balances.step(by),
            Tab::Waiting => self.waiting.step(by),
            Tab::Activity => self.activity.step(by),
            Tab::Requests => self.requests.step(by),
            Tab::Issuer => self.owned.step(by),
            Tab::Permissions => self.permissions.step(by),
            Tab::Subs => self.subs.step(by),
        }
    }

    fn refuse(&mut self, why: &str) -> Act {
        self.failed = true;
        self.message = why.to_string();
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
            Mode::Form(form) => {
                let last = form.fields.len() - 1;
                // Leaving the recipient's field of the send form: whose
                // account that is, if Profiles says.
                let recipient = (form.command == "send" && form.focus == 0 && matches!(code, "Tab" | "Down" | "Enter"))
                    .then(|| form.fields[0].trim().to_string())
                    .filter(|to| !to.is_empty());
                match code {
                    "Esc" => self.mode = Mode::Normal,
                    "Tab" | "Down" => form.focus = (form.focus + 1) % (last + 1),
                    "BackTab" | "Up" => form.focus = (form.focus + last) % (last + 1),
                    "Enter" if form.focus < last => form.focus += 1,
                    "Enter" => {
                        let line = form.line();
                        self.mode = Mode::Normal;
                        return Act::Line(line);
                    }
                    _ => {
                        let focus = form.focus;
                        Self::typed(&mut form.fields[focus], key);
                    }
                }
                match recipient {
                    Some(to) => Act::Name(to),
                    None => Act::Nothing,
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
            Mode::Confirm { line, .. } => match code {
                "Enter" => {
                    let line = std::mem::take(line);
                    self.mode = Mode::Normal;
                    Act::Line(line)
                }
                "Esc" | "q" | "n" => {
                    self.mode = Mode::Normal;
                    Act::Nothing
                }
                _ => Act::Nothing,
            },
            Mode::Asking(approval) => {
                let id = approval.request.id.clone();
                let payment = approval.request.what == api::what::PAYMENT;
                let known = matches!(approval.request.what.as_str(), api::what::PAYMENT | api::what::PERMISSION | api::what::BALANCES);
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
                            return Act::DecideStanding(id, f[0].trim().to_string(), f[1].trim().to_string(), f[2].trim().to_string());
                        }
                        _ => {
                            let focus = form.focus;
                            Self::typed(&mut form.fields[focus], key);
                        }
                    }
                    return Act::Nothing;
                }
                match code {
                    "a" if known => Act::Decide(id, true),
                    "d" => Act::Decide(id, false),
                    // A payment, and whatever like it comes later: the
                    // limits are the user's to set, from what was proposed.
                    "f" if payment => {
                        let asked = approval.request.standing.clone().unwrap_or_else(|| api::Limits {
                            each: approval.request.amount.clone(),
                            total: approval.request.amount.clone(),
                            days: 30,
                        });
                        let mut form = Form::new(" Without asking, in future ", "", &["Each", "Total", "Days"], "");
                        form.fields = vec![asked.each, asked.total, asked.days.to_string()];
                        approval.limits = Some(form);
                        Act::Nothing
                    }
                    _ => Act::Nothing,
                }
            }
            Mode::Token(token) => {
                let id = token.id.to_string();
                let held = self.held.rows.iter().find(|h| h.token_id == token.id && h.withdrawable).cloned();
                let form = match code {
                    "Esc" | "Backspace" | "q" | "Enter" => {
                        self.mode = Mode::Normal;
                        return Act::Nothing;
                    }
                    "s" => send_form(&id),
                    "d" => Form::new(" Deposit ", "deposit", &["Amount", "Token", "With", "Type", MEMO], "With: the account that will hold it for you. Type: the escrow's type number")
                        .with(1, id),
                    "w" => {
                        let form = Form::new(" Withdraw ", "withdraw", &["Amount", "Token", "From", "Type", "Tag"], "From: the account that holds it for you (see the list above)")
                            .with(1, id);
                        match held {
                            Some(h) => form.with(2, h.custodian).with(3, h.kind.to_string()).with(4, h.tag).with(0, h.amount),
                            None => form,
                        }
                    }
                    "b" => Form::new(" Burn ", "burn", &["Amount", "Token", MEMO], "Burned tokens are gone for good").with(1, id),
                    "a" => return Act::Line(format!("accept {id}")),
                    "k" => return Act::Line(format!("ask {id}")),
                    "r" => return Act::Line(format!("reject {id}")),
                    _ => return Act::Nothing,
                };
                self.mode = Mode::Form(form);
                Act::Nothing
            }
            Mode::Normal => {
                let at = TABS.iter().position(|t| *t == self.tab).unwrap_or(0);
                match code {
                    // The top level: Esc leaves the app (the client then
                    // shows the landing page), as q does.
                    "q" | "Esc" => return Act::Quit,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" => return Act::Show(TABS[code.parse::<usize>().unwrap() - 1]),
                    "Tab" | "Right" => return Act::Show(TABS[(at + 1) % TABS.len()]),
                    "BackTab" | "Left" => return Act::Show(TABS[(at + TABS.len() - 1) % TABS.len()]),
                    "Down" | "j" => return self.moved(1),
                    "Up" | "k" => return self.moved(-1),
                    "PageDown" => return self.moved(10),
                    "PageUp" => return self.moved(-10),
                    ":" => {
                        self.mode = Mode::Command(String::new());
                        return Act::Nothing;
                    }
                    "s" => {
                        let token = match self.balances.current() {
                            Some(balance) => balance.token.label().to_ascii_lowercase().trim_start_matches('#').to_string(),
                            None => String::new(),
                        };
                        self.mode = Mode::Form(send_form(&token));
                        return Act::Nothing;
                    }
                    _ => {}
                }
                match self.tab {
                    Tab::Balances if code == "Enter" => match self.balances.current() {
                        Some(balance) => Act::Details(balance.token.id),
                        None => Act::Nothing,
                    },
                    Tab::Waiting if matches!(code, "a" | "d" | "c") => match self.waiting.current().cloned() {
                        Some(t) if t.incoming && code == "a" => Act::Line(format!("accepttransfer {} {} {}", t.token_id, t.creditor, t.tag)),
                        Some(t) if t.incoming && code == "d" => Act::Line(format!("declinetransfer {} {} {}", t.token_id, t.creditor, t.tag)),
                        Some(t) if !t.incoming && code == "c" => Act::Line(format!("taketransfer {} {} {}", t.token_id, t.debitor, t.tag)),
                        Some(t) if t.incoming => self.refuse("This one waits for you: a accepts it, d declines it"),
                        Some(_) => self.refuse("You sent this one: c takes it back"),
                        None => Act::Nothing,
                    },
                    Tab::Issuer => self.issuer_key(code),
                    Tab::Subs => {
                        let current = self.subs.current().cloned();
                        let token = |s: &api::SubAccount| s.token.to_ascii_lowercase().trim_start_matches('#').to_string();
                        let form = match (code, current) {
                            ("n", _) => Form::new(
                                " A new sub-account ",
                                "sub new",
                                &["Name", "Token", "Amount", "Keep"],
                                "Name: up to 16 bytes, kept on the chain as written. Amount: what to put in it now. Keep: y stays at 0 when emptied; n: gone when empty",
                            ),
                            ("d", Some(s)) => Form::new(" Into the sub-account ", "sub in", &["Name", "Token", "Amount"], "From your balance").with(0, s.name.clone()).with(1, token(&s)),
                            ("w", Some(s)) => Form::new(" Out of the sub-account ", "sub out", &["Name", "Token", "Amount"], "Back to your balance").with(0, s.name.clone()).with(1, token(&s)),
                            ("m", Some(s)) => Form::new(" To another sub-account ", "sub move", &["From", "To", "Token", "Amount"], "Both are yours, of the same token")
                                .with(0, s.name.clone())
                                .with(2, token(&s)),
                            ("r", Some(s)) if !s.named => {
                                Form::new(" Its name ", "sub name", &["Name", "Token"], "Made by an older wallet, which kept names on the device: say the name it was given").with(1, token(&s))
                            }
                            ("r", Some(_)) => return self.refuse("This one has its name: it is read from the chain"),
                            ("d" | "w" | "m" | "r", None) => return self.refuse("You have no sub-account yet: n makes one"),
                            _ => return Act::Nothing,
                        };
                        self.mode = Mode::Form(form);
                        Act::Nothing
                    }
                    Tab::Permissions => match code {
                        "a" => {
                            self.mode = Mode::Form(Form::new(
                                " Let an app take payments ",
                                "allow",
                                &["App", "Token", "Each", "Total", "Days"],
                                "Each: the most one payment may be. Total: the most in any Days days",
                            ));
                            Act::Nothing
                        }
                        "r" => {
                            // A request that waited (it could not be
                            // presented when it was made): decide it now.
                            match self.asked.first() {
                                Some(asking) => Act::Open(asking.id.clone()),
                                None => Act::Nothing,
                            }
                        }
                        "x" => match self.permissions.current() {
                            Some(api::StandingPermission { app, token_id, to: Some(to), .. }) => Act::Line(format!(
                                "revokepay {app} {token_id} {} {} {} {}",
                                to.trustee,
                                to.beneficiary,
                                to.kind,
                                if to.tag.is_empty() { "-" } else { to.tag.as_str() }
                            )),
                            Some(p) => Act::Line(format!("revoke {} {}", p.app, p.token_id)),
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
            self.mode = Mode::Form(Form::new(" A new token ", "create", &["Decimals", "At most"], "At most: how many can ever exist, e.g. 1000000"));
            return Act::Nothing;
        }
        let Some(owned) = self.owned.current().cloned() else {
            return if matches!(code, "m" | "r" | "f" | "i" | "x" | "y" | "e" | "u" | "o") {
                self.refuse("You own no token yet: n makes one")
            } else {
                Act::Nothing
            };
        };
        let id = owned.token.id.to_string();
        let form = match code {
            "o" if owned.ownership_pending => return Act::Line(format!("own {id}")),
            "o" => return self.refuse("You own this token already"),
            "m" => Form::new(" Mint ", "mint", &["Amount", "Token", MEMO], "New tokens go to your balance").with(1, id),
            "r" => Form::new(" Recall ", "recall", &["Amount", "Token", "From", MEMO], "Takes tokens back from a holder's balance").with(1, id),
            "f" => return Act::Line(format!("flag {id} unrecallable {}", if owned.token.unrecallable { "off" } else { "on" })),
            "i" => Form::new(" Icon ", "icon", &["Token", "File"], "A .png, .jpg or .webp file on this computer, at most 32 KiB").with(0, id),
            "x" => return Act::Line(format!("noicon {id}")),
            "y" => Form::new(" Buy a symbol ", "buy", &["Symbol", "Token"], "3 to 7 letters. The price is shown before anything is bought").with(1, id),
            "e" => {
                let form = Form::new(" Put a symbol you hold on a token ", "name", &["Token", "Symbol"], "A symbol of yours that is on no token").with(0, id);
                match self.symbols.first() {
                    Some(held) => form.with(1, held.symbol.clone()),
                    None => form,
                }
            }
            "u" => return Act::Line(format!("unname {id}")),
            _ => return Act::Nothing,
        };
        self.mode = Mode::Form(form);
        Act::Nothing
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
            (Mode::Confirm { .. }, _) => "Enter: buy   Esc: no",
            (Mode::Asking(approval), _) if approval.limits.is_some() => "Tab next field   Enter on the last field: approve with these limits   Esc back",
            (Mode::Asking(approval), _) if approval.request.what == api::what::PAYMENT => "a approve once   f approve and allow in future   d decline",
            (Mode::Asking(_), _) => "a allow   d decline",
            (Mode::Token(_), _) => "s send  d deposit  w withdraw  b burn  a accept deposits  k ask first  r reject  Esc back",
            (_, Tab::Balances) => "1-6 screens   ↑↓ move   Enter token   s send   : command   q quit",
            (_, Tab::Waiting) => "1-6 screens   ↑↓ move   a accept   d decline   c take back   q quit",
            (_, Tab::Issuer) => "n new  m mint  r recall  f recallable  i icon  x no icon  y buy symbol  e name  u unname  o own",
            (_, Tab::Subs) => "1-7 screens   ↑↓ move   n new   d put in   w take out   m move to another   r name it   Esc leave",
            (_, Tab::Permissions) => "1-6 screens   ↑↓ move   a allow an app   x take it back   r decide a request   q quit",
            _ => "1-6 screens   ↑↓ move (more is loaded as you go)   s send   : command   q quit",
        }
    }
}

/// The three commands of the Waiting screen: by the transfer's own key, as
/// the list gave it (a tag is not something a person types).
async fn transfer_line(words: &[&str]) -> Option<Result<String>> {
    let (what, token, other, tag) = match words {
        [what @ ("accepttransfer" | "declinetransfer" | "taketransfer"), token, other, tag] => (*what, *token, *other, *tag),
        _ => return None,
    };
    let Ok(token) = token.parse::<u32>() else { return Some(Err(pcp::Error::new("not a token"))) };
    let (other, tag) = (other.to_string(), tag.to_string());
    let result = match what {
        "accepttransfer" => plugin().accept(token, other.clone(), tag).await.map(|r| sent(&format!("Accepted the transfer from {other}"), &r)),
        "declinetransfer" => plugin().decline(token, other.clone(), tag).await.map(|r| sent(&format!("Declined the transfer from {other}"), &r)),
        _ => plugin().cancel(token, other.clone(), tag).await.map(|r| sent(&format!("Took back the transfer to {other}"), &r)),
    };
    Some(result)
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
        if let Some(row) = key.code.strip_prefix("row:").and_then(|row| row.parse::<u16>().ok()) {
            return self.mouse(Mouse { kind: "down".to_string(), x: 0, y: row.saturating_add(3) }).await;
        }
        let act = with(|w| w.on_key(&key));
        match act {
            Act::Line(text) => {
                let words: Vec<&str> = text.split_whitespace().collect();
                with(|w| {
                    w.busy = true;
                    w.failed = false;
                    w.message = "Working…".to_string();
                });
                redraw();
                match transfer_line(&words).await {
                    Some(result) => say(&result),
                    None => say(&line(text.clone()).await),
                }
            }
            other => run(other).await,
        }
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
            "down" if mouse.y >= 3 && matches!(w.mode, Mode::Normal) => {
                // A click on a row of the list selects it; on the row that
                // is selected already, it opens it (a token's details).
                let row = (mouse.y - 3) as usize + draw::first_row(w);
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
                        let len = w.balances.rows.len();
                        if pick(&mut w.balances.selected, len) {
                            return match w.balances.current() {
                                Some(balance) => Act::Details(balance.token.id),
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
                        let len = w.subs.rows.len();
                        pick(&mut w.subs.selected, len);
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

// What the plugin says changed. The view reads again what it shows of it;
// it never computes what the plugin holds, nor folds an event into a list.
impl EventsHandler for View {
    async fn synced(&self, _block: u32) -> Result<()> {
        load_summary().await?;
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
        redraw();
        Ok(())
    }

    async fn answered(&self, _block: u32, _reason: String) -> Result<()> {
        load_summary().await?;
        redraw();
        Ok(())
    }

    async fn balance_changed(&self, _balance: api::BalanceLine) -> Result<()> {
        changed(Tab::Balances).await
    }

    async fn escrow_changed(&self, _token_id: u32) -> Result<()> {
        changed(Tab::Waiting).await?;
        changed(Tab::Subs).await?;
        if with(|w| w.held.loaded) {
            load_held().await?;
            redraw();
        }
        Ok(())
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

    async fn owned_changed(&self) -> Result<()> {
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
                Err(error) if api::is_no_request(&error) => Some("That request is no longer waiting: it was withdrawn, or its time ran out."),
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
