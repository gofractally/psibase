//! The token wallet on a terminal: `tokens2`'s `/cli.view.wasm`.
//!
//! A view holds no logic. It shows pages of what its app's client plugin
//! holds, asks for the next page when a list is scrolled, applies the
//! plugin's events to what it shows (or asks for that page again), and
//! turns keys into the plugin's commands. It draws with `ratatui` into a
//! frame the client puts on the screen; it cannot draw outside its region,
//! and it never asks the user a question: confirming a transaction is the
//! client's to do.
//!
//! Screens: Balances (live), a token's details, Waiting (accept, decline,
//! take back), Activity (paged history), Requests (what was asked and what
//! became of it); a send form (`s`); a command line (`:send bob 5 psi`).

mod draw;

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Connection, Page, PageInfo, Remote, Result};
use std::cell::RefCell;
use tokens2_client_api::{self as api, events::ApiHandler as EventsHandler};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Balances,
    Waiting,
    Activity,
    Requests,
}

pub const TABS: [Tab; 4] = [Tab::Balances, Tab::Waiting, Tab::Activity, Tab::Requests];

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
}

/// The send form.
#[derive(Default, Clone)]
pub struct Form {
    /// To, amount, token, memo.
    pub fields: [String; 4],
    pub focus: usize,
}

pub const FORM_LABELS: [&str; 4] = ["To", "Amount", "Token", "Memo"];

pub enum Mode {
    Normal,
    Form(Form),
    Command(String),
    /// A token's details.
    Token(api::TokenInfo),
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
    /// What the last command came to, or what is going on.
    pub message: String,
    pub failed: bool,
    pub busy: bool,
    /// Something of the user's moved since the activity shown was read.
    activity_old: bool,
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
        message: String::new(),
        failed: false,
        busy: false,
        activity_old: false,
    });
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

fn say(result: &Result<String>) {
    with(|w| {
        w.busy = false;
        match result {
            Ok(text) => {
                w.message = text.clone();
                w.failed = false;
            }
            Err(error) => {
                w.message = error.to_string();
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
// Asking the plugin for what is shown

async fn load_summary() -> Result<()> {
    let summary = plugin().summary().await?;
    with(|w| w.summary = Some(summary));
    Ok(())
}

/// The first page of a list again, as long as what is loaded (so that a
/// list that was scrolled stays as long).
fn again<T>(list: &mut List<T>, size: u32) -> Page {
    list.loading = true;
    Page::first((list.rows.len() as u32).clamp(size, pcp::page::MAX_PAGE))
}

async fn load_balances() -> Result<()> {
    let page = with(|w| {
        let size = w.page_size();
        again(&mut w.balances, size)
    });
    let rows = plugin().balances(page).await?;
    with(|w| w.balances.set(rows));
    Ok(())
}

async fn load_waiting() -> Result<()> {
    let page = with(|w| {
        let size = w.page_size();
        again(&mut w.waiting, size)
    });
    let rows = plugin().waiting(page).await?;
    with(|w| w.waiting.set(rows));
    Ok(())
}

async fn load_activity() -> Result<()> {
    let page = with(|w| {
        w.activity_old = false;
        let size = w.page_size();
        again(&mut w.activity, size)
    });
    let rows = plugin().history(0, page).await?;
    with(|w| {
        w.activity_block = rows.block;
        // Read at a block behind the wallet's: asked for again at the next
        // block.
        w.activity_old = w.summary.as_ref().map_or(false, |s| rows.block < s.block);
        w.activity.set(rows);
    });
    Ok(())
}

async fn load_requests() -> Result<()> {
    let page = with(|w| {
        let size = w.page_size();
        again(&mut w.requests, size)
    });
    let rows = plugin().requests(page).await?;
    with(|w| w.requests.set(rows));
    Ok(())
}

/// The next page of the list that is shown: scrolling asks for more.
async fn load_more() -> Result<()> {
    let (tab, size) = with(|w| (w.tab, w.page_size()));
    match tab {
        Tab::Balances => {
            let cursor = with(|w| {
                w.balances.loading = true;
                w.balances.info.end_cursor.clone()
            });
            let rows = plugin().balances(Page::after(size, cursor)).await?;
            with(|w| w.balances.append(rows));
        }
        Tab::Waiting => {
            let cursor = with(|w| {
                w.waiting.loading = true;
                w.waiting.info.end_cursor.clone()
            });
            let rows = plugin().waiting(Page::after(size, cursor)).await?;
            with(|w| w.waiting.append(rows));
        }
        Tab::Activity => {
            let cursor = with(|w| {
                w.activity.loading = true;
                w.activity.info.end_cursor.clone()
            });
            let rows = plugin().history(0, Page::after(size, cursor)).await?;
            with(|w| w.activity.append(rows));
        }
        Tab::Requests => {
            let cursor = with(|w| {
                w.requests.loading = true;
                w.requests.info.end_cursor.clone()
            });
            let rows = plugin().requests(Page::after(size, cursor)).await?;
            with(|w| w.requests.append(rows));
        }
    }
    Ok(())
}

/// What the tab that is shown needs, if it does not have it.
async fn load_shown() -> Result<()> {
    let (tab, need) = with(|w| {
        let need = match w.tab {
            Tab::Balances => !w.balances.loaded,
            Tab::Waiting => !w.waiting.loaded,
            Tab::Activity => !w.activity.loaded || w.activity_old,
            Tab::Requests => !w.requests.loaded,
        };
        (w.tab, need)
    });
    if !need {
        return Ok(());
    }
    match tab {
        Tab::Balances => load_balances().await,
        Tab::Waiting => load_waiting().await,
        Tab::Activity => load_activity().await,
        Tab::Requests => load_requests().await,
    }
}

async fn show(tab: Tab) {
    with(|w| {
        w.tab = tab;
        w.mode = Mode::Normal;
    });
    redraw();
    let result = load_shown().await;
    if let Err(error) = result {
        say(&Err(error));
    }
    redraw();
}

// ---------------------------------------------------------------------
// Commands

/// What a key asked for that needs the plugin.
enum Act {
    Nothing,
    Quit,
    Show(Tab),
    More,
    Send(Form),
    Line(String),
    Accept(api::PendingTransfer),
    Decline(api::PendingTransfer),
    TakeBack(api::PendingTransfer),
    Details(u32),
    SetState(u32, &'static str),
}

async fn token_named(name: &str) -> Result<api::TokenInfo> {
    plugin().find_token(name.to_string()).await?.ok_or_else(|| pcp::Error::new(format!("there is no token {name}")))
}

fn sent(what: &str, receipt: &api::Receipt) -> String {
    let short: String = receipt.transaction.chars().take(12).collect();
    format!("{what}  ·  transaction {short}…")
}

async fn send(form: Form) -> Result<String> {
    let [to, amount, token, memo] = form.fields;
    let token = token_named(if token.trim().is_empty() { "1" } else { token.trim() }).await?;
    let receipt = plugin().send(token.id, to.trim().to_string(), amount.trim().to_string(), memo, false).await?;
    Ok(sent(&format!("Sent {} {} to {}", amount.trim(), token.label(), to.trim()), &receipt))
}

/// `:send bob 5 psi lunch`, `:burn 1 psi`, `:watch 3`, `:unwatch 3`,
/// `:accept psi`, `:ask psi`, `:reject psi`, `:token psi`, `:q`
async fn line(text: String) -> Result<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        ["q"] | ["quit"] => {
            term::client().quit();
            Ok(String::new())
        }
        ["send", to, amount, token, memo @ ..] => {
            send(Form { fields: [to.to_string(), amount.to_string(), token.to_string(), memo.join(" ")], focus: 0 }).await
        }
        ["burn", amount, token, memo @ ..] => {
            let token = token_named(token).await?;
            let receipt = plugin().burn(token.id, amount.to_string(), memo.join(" ")).await?;
            Ok(sent(&format!("Burned {amount} {}", token.label()), &receipt))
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
        _ => Err(pcp::Error::new(
            "commands: send <to> <amount> <token> [memo] · burn <amount> <token> · accept|ask|reject <token> · watch|unwatch <token> · token <token> · q",
        )),
    }
}

async fn run(act: Act) {
    let busy = |text: &str| {
        with(|w| {
            w.busy = true;
            w.failed = false;
            w.message = text.to_string();
        });
        redraw();
    };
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
        Act::Send(form) => {
            busy("Sending… (clpsi asks you to confirm)");
            say(&send(form).await);
        }
        Act::Line(text) => {
            busy("Working…");
            say(&line(text).await);
        }
        Act::Accept(t) => {
            busy("Accepting…");
            let result = plugin().accept(t.token_id, t.creditor.clone(), t.tag.clone()).await;
            say(&result.map(|r| sent(&format!("Accepted {} {} from {}", t.amount, t.token, t.creditor), &r)));
        }
        Act::Decline(t) => {
            busy("Declining…");
            let result = plugin().decline(t.token_id, t.creditor.clone(), t.tag.clone()).await;
            say(&result.map(|r| sent(&format!("Declined {} {} from {}", t.amount, t.token, t.creditor), &r)));
        }
        Act::TakeBack(t) => {
            busy("Taking it back…");
            let result = plugin().cancel(t.token_id, t.debitor.clone(), t.tag.clone()).await;
            say(&result.map(|r| sent(&format!("Took back {} {} from {}", t.amount, t.token, t.debitor), &r)));
        }
        Act::Details(id) => {
            let result = plugin().token(id).await;
            match result {
                Ok(Some(token)) => {
                    with(|w| w.mode = Mode::Token(token));
                    redraw();
                }
                Ok(None) => say(&Err(pcp::Error::new(format!("there is no token {id}")))),
                Err(error) => say(&Err(error)),
            }
        }
        Act::SetState(id, state) => {
            busy("Changing…");
            let result = plugin().set_token_state(id, state.to_string()).await;
            say(&result.map(|r| sent(&format!("Deposits of #{id}: {state}"), &r)));
        }
    }
}

// ---------------------------------------------------------------------
// Keys: what they change in the view, and what they ask of the plugin

impl Wallet {
    fn step(&mut self, by: isize) -> bool {
        match self.tab {
            Tab::Balances => self.balances.step(by),
            Tab::Waiting => self.waiting.step(by),
            Tab::Activity => self.activity.step(by),
            Tab::Requests => self.requests.step(by),
        }
    }

    fn send_form(&self) -> Form {
        let mut form = Form::default();
        if let Some(balance) = self.balances.current() {
            form.fields[2] = balance.token.label().to_ascii_lowercase().trim_start_matches('#').to_string();
        }
        form
    }

    fn on_key(&mut self, key: &Key) -> Act {
        let code = key.code.as_str();
        match &mut self.mode {
            Mode::Form(form) => {
                match code {
                    "Esc" => self.mode = Mode::Normal,
                    "Tab" | "Down" => form.focus = (form.focus + 1) % 4,
                    "BackTab" | "Up" => form.focus = (form.focus + 3) % 4,
                    "Backspace" => {
                        form.fields[form.focus].pop();
                    }
                    "Enter" if form.focus < 3 => form.focus += 1,
                    "Enter" => {
                        let form = form.clone();
                        self.mode = Mode::Normal;
                        return Act::Send(form);
                    }
                    c if c.chars().count() == 1 && !key.ctrl => form.fields[form.focus].push_str(c),
                    _ => {}
                }
                Act::Nothing
            }
            Mode::Command(text) => {
                match code {
                    "Esc" => self.mode = Mode::Normal,
                    "Backspace" => {
                        if text.pop().is_none() {
                            self.mode = Mode::Normal;
                        }
                    }
                    "Enter" => {
                        let text = std::mem::take(text);
                        self.mode = Mode::Normal;
                        return Act::Line(text);
                    }
                    c if c.chars().count() == 1 && !key.ctrl => text.push_str(c),
                    _ => {}
                }
                Act::Nothing
            }
            Mode::Token(token) => {
                let id = token.id;
                match code {
                    "Esc" | "Backspace" | "q" | "Enter" => {
                        self.mode = Mode::Normal;
                        Act::Nothing
                    }
                    "s" => {
                        let mut form = Form::default();
                        form.fields[2] = id.to_string();
                        self.mode = Mode::Form(form);
                        Act::Nothing
                    }
                    "a" => Act::SetState(id, api::state::ACCEPT),
                    "k" => Act::SetState(id, api::state::ASK),
                    "r" => Act::SetState(id, api::state::REJECT),
                    _ => Act::Nothing,
                }
            }
            Mode::Normal => match code {
                "q" => Act::Quit,
                "1" => Act::Show(Tab::Balances),
                "2" => Act::Show(Tab::Waiting),
                "3" => Act::Show(Tab::Activity),
                "4" => Act::Show(Tab::Requests),
                "Tab" | "Right" => Act::Show(TABS[(TABS.iter().position(|t| *t == self.tab).unwrap_or(0) + 1) % 4]),
                "BackTab" | "Left" => Act::Show(TABS[(TABS.iter().position(|t| *t == self.tab).unwrap_or(0) + 3) % 4]),
                "Down" | "j" => self.moved(1),
                "Up" | "k" => self.moved(-1),
                "PageDown" => self.moved(10),
                "PageUp" => self.moved(-10),
                ":" => {
                    self.mode = Mode::Command(String::new());
                    Act::Nothing
                }
                "s" => {
                    self.mode = Mode::Form(self.send_form());
                    Act::Nothing
                }
                "Enter" if self.tab == Tab::Balances => match self.balances.current() {
                    Some(balance) => Act::Details(balance.token.id),
                    None => Act::Nothing,
                },
                "a" | "d" | "c" if self.tab == Tab::Waiting => match self.waiting.current().cloned() {
                    Some(t) if t.incoming && code == "a" => Act::Accept(t),
                    Some(t) if t.incoming && code == "d" => Act::Decline(t),
                    Some(t) if !t.incoming && code == "c" => Act::TakeBack(t),
                    Some(t) => {
                        self.failed = true;
                        self.message = if t.incoming {
                            "This one waits for you: a accepts it, d declines it".to_string()
                        } else {
                            "You sent this one: c takes it back".to_string()
                        };
                        Act::Nothing
                    }
                    None => Act::Nothing,
                },
                _ => Act::Nothing,
            },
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
            (Mode::Form(_), _) => "Tab next field   Enter send   Esc cancel",
            (Mode::Command(_), _) => "Enter run   Esc cancel",
            (Mode::Token(_), _) => "s send   a accept deposits   k ask first   r reject   Esc back",
            (_, Tab::Balances) => "1-4 screens   ↑↓ move   Enter token   s send   : command   q quit",
            (_, Tab::Waiting) => "1-4 screens   ↑↓ move   a accept   d decline   c take back   q quit",
            _ => "1-4 screens   ↑↓ move (more is loaded as you go)   s send   : command   q quit",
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
                load_balances().await
            }
            .await;
            if let Err(error) = result {
                say(&Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let act = with(|w| w.on_key(&key));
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
            "down" if mouse.y >= 3 && matches!(w.mode, Mode::Normal) => {
                // A click on a row of the list selects it.
                let row = (mouse.y - 3) as usize + draw::first_row(w);
                match w.tab {
                    Tab::Balances if row < w.balances.rows.len() => w.balances.selected = row,
                    Tab::Waiting if row < w.waiting.rows.len() => w.waiting.selected = row,
                    Tab::Activity if row < w.activity.rows.len() => w.activity.selected = row,
                    Tab::Requests if row < w.requests.rows.len() => w.requests.selected = row,
                    _ => {}
                }
                Act::Nothing
            }
            _ => Act::Nothing,
        });
        run(act).await;
        Ok(())
    }
}

// What the plugin says changed. The view applies it to the page it shows,
// or asks for that page again; it never computes what the plugin holds.
impl EventsHandler for View {
    async fn synced(&self, _block: u32) -> Result<()> {
        load_summary().await?;
        load_shown().await?;
        redraw();
        Ok(())
    }

    async fn stale(&self, _reason: String) -> Result<()> {
        // The summary says so; reads still answer from what is held.
        let summary = plugin().summary();
        // Before the first answer `summary` waits, and so would this: only
        // an answer that comes changes what is shown.
        if let Ok(summary) = summary.await {
            with(|w| w.summary = Some(summary));
            redraw();
        }
        Ok(())
    }

    async fn balance_changed(&self, balance: api::BalanceLine) -> Result<()> {
        let gone = [&balance.amount, &balance.held_for_me, &balance.held_for_others]
            .iter()
            .all(|a| !a.bytes().any(|b| b.is_ascii_digit() && b != b'0'))
            && balance.state == api::state::ASK;
        let apply_here = with(|w| {
            w.activity_old = true;
            let id = balance.token.id;
            match w.balances.rows.iter().position(|b| b.token.id == id) {
                Some(at) if gone => {
                    w.balances.rows.remove(at);
                    w.balances.selected = w.balances.selected.min(w.balances.rows.len().saturating_sub(1));
                    true
                }
                Some(at) => {
                    w.balances.rows[at] = balance.clone();
                    true
                }
                // Not on a page that is shown. It belongs on one if it
                // sorts before the end of what is loaded, or all is loaded.
                None => gone || (w.balances.info.has_next_page && w.balances.rows.last().map_or(false, |l| l.token.id < id)),
            }
        });
        if !apply_here {
            load_balances().await?;
        }
        redraw();
        Ok(())
    }

    async fn escrow_changed(&self, _token_id: u32) -> Result<()> {
        with(|w| w.activity_old = true);
        if with(|w| w.waiting.loaded) {
            load_waiting().await?;
        }
        redraw();
        Ok(())
    }

    async fn token_changed(&self, token: api::TokenInfo) -> Result<()> {
        with(|w| {
            for balance in &mut w.balances.rows {
                if balance.token.id == token.id {
                    balance.token = token.clone();
                }
            }
            if let Mode::Token(shown) = &mut w.mode {
                if shown.id == token.id {
                    *shown = token.clone();
                }
            }
        });
        redraw();
        Ok(())
    }

    async fn request_changed(&self, request: api::Request) -> Result<()> {
        let known = with(|w| match w.requests.rows.iter_mut().find(|r| r.id == request.id) {
            Some(row) => {
                *row = request.clone();
                true
            }
            None => !w.requests.loaded,
        });
        if !known {
            load_requests().await?;
        }
        redraw();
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
