//! The landing page on a terminal: `www`'s `/cli/cli.wasm`.
//!
//! What `clpsi` opens when it is started with no app, and what F1 comes
//! back to. Signed out: the network, its head block ticking, "Sign in"
//! and "Create an account", and the apps there are. Signed in: the user's
//! apps as cards, each as its own client plugin describes itself; Enter
//! opens one.
//!
//! Like every view it holds no logic and talks to its own app's plugin
//! only. Three things are the CLIENT's and it asks the client for them:
//! which apps can be opened here (`apps`), opening one (`open`), and
//! signing in, out or as somebody else (`sign_in`, `sign_out`,
//! `switch_to`): a view draws no sign-in and sees no key.

use psibase_client_plugin::term::{
    self, view::ApiHandler as ViewHandler, AppEntry, Identity, Key, Mouse, Screen,
};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use www_client_api::{self as api, events::ApiHandler as EventsHandler};

#[derive(Clone, PartialEq)]
enum Row {
    SignIn,
    Create,
    App(usize),
}

#[derive(Default)]
struct Home {
    screen: Option<Screen>,
    identity: Option<Identity>,
    block: u32,
    live: bool,
    apps: Vec<AppEntry>,
    cards: Vec<api::AppCard>,
    /// The network's apps that are installed here, as the plugin has them
    /// (gofractally/psibase#2438): the same list the web page shows.
    network_apps: Vec<api::NetworkApp>,
    selected: usize,
    message: String,
    /// Blocks heard since the cards were last read.
    since_read: u32,
}

thread_local! {
    static HOME: RefCell<Home> = RefCell::new(Home::default());
    static CARDS: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Home) -> R) -> R {
    HOME.with(|h| f(&mut h.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

impl Home {
    fn signed_in(&self) -> bool {
        self.identity.as_ref().map_or(false, |i| !i.user.is_empty())
    }
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.signed_in() {
            rows.push(Row::SignIn);
            rows.push(Row::Create);
        }
        rows.extend((0..self.apps.len()).map(Row::App));
        rows
    }
    fn hint(&self) -> &'static str {
        match self.signed_in() {
            true => "↑↓ Enter, or a number: open an app   s another account   o sign out   q quit",
            false => "↑↓ and Enter: choose   s sign in   q quit",
        }
    }
    fn card(&self, app: &str) -> Option<&api::AppCard> {
        self.cards.iter().find(|card| card.app == app)
    }
}

fn redraw() {
    with(|h| {
        let Some(mut screen) = h.screen.take() else {
            return;
        };
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let dim = Style::new().fg(Color::DarkGray);
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let rows = h.rows();
        let network = h
            .identity
            .as_ref()
            .map(|i| i.network.clone())
            .unwrap_or_default();
        let block = match (h.block, h.live) {
            (0, _) => Span::styled("connecting to the network…", dim),
            (block, true) => Span::styled(format!("block #{block}"), Style::new().fg(Color::Green)),
            (block, false) => Span::styled(
                format!("block #{block} (not live now)"),
                Style::new().fg(Color::Yellow),
            ),
        };
        let mut lines = vec![Line::styled(network.clone(), head)];
        let who = match h.identity.as_ref().map(|i| i.user.as_str()) {
            None => "…".to_string(),
            Some("") => "a psibase network".to_string(),
            Some(user) => format!("signed in as {user}"),
        };
        lines.push(Line::from(vec![
            Span::raw(format!("  {who}   ·   ")),
            block,
        ]));
        lines.push(Line::from(""));
        let mark = |row: &Row| {
            if rows.get(h.selected) == Some(row) {
                "▸"
            } else {
                " "
            }
        };
        let style = |row: &Row| {
            if rows.get(h.selected) == Some(row) {
                bold
            } else {
                Style::new()
            }
        };
        let mut hits: Vec<(usize, usize, String)> = Vec::new();
        if h.identity.is_some() && !h.signed_in() {
            // What can be pointed at: (first line, lines, the key it stands for).
            hits.push((lines.len(), 1, "s".to_string()));
            lines.push(Line::styled(
                format!("{} Sign in", mark(&Row::SignIn)),
                style(&Row::SignIn),
            ));
            lines.push(Line::styled(
                format!("{} Create an account", mark(&Row::Create)),
                style(&Row::Create),
            ));
            lines.push(Line::from(""));
            lines.push(Line::styled("Apps on this network", head));
        } else if h.signed_in() {
            lines.push(Line::styled("Your apps", head));
        }
        if h.identity.is_some() && h.apps.is_empty() {
            lines.push(Line::styled(
                "  No app with a view for a terminal was found.",
                dim,
            ));
        }
        for (i, app) in h.apps.iter().enumerate() {
            let row = Row::App(i);
            let first = lines.len();
            let card = h.card(&app.name);
            // WHAT THE APP IS CALLED: the one list's name (the same as in the dock), else what the app's own card
            // says, else its account's name. The account's name is not shown beside a name: a person reads the name.
            let known = psibase_client_plugin::apps::of(&app.name);
            let title = known
                .map(|a| a.name.to_string())
                .or_else(|| card.map(|c| c.title.clone()))
                .unwrap_or_else(|| app.name.clone());
            let open = if app.open {
                "open, live in the background"
            } else {
                ""
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} {}  {title:<14}", mark(&row), i + 1),
                    style(&row),
                ),
                Span::styled(open.to_string(), dim),
            ]));
            if let Some(card) = card {
                for line in &card.lines {
                    lines.push(Line::from(format!("       {line}")));
                }
                if !card.notice.is_empty() {
                    lines.push(Line::styled(
                        format!("       ⚑ {}", card.notice),
                        Style::new().fg(Color::Yellow),
                    ));
                }
            }
            // The whole card opens the app, as its number does.
            if i < 9 {
                hits.push((first, lines.len() - first, (i + 1).to_string()));
            }
        }
        // The network's apps that are not in the list above (no view for a
        // terminal, or not opened here yet): said, with where they are.
        if h.signed_in() {
            let more: Vec<&api::NetworkApp> = h
                .network_apps
                .iter()
                .filter(|app| !h.apps.iter().any(|mine| mine.name == app.app))
                .collect();
            if !more.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::styled("Also on this network", head));
                for app in more {
                    lines.push(Line::from(vec![
                        Span::raw(format!("     {:<14}", app.name)),
                        Span::styled(format!("{}.{network}", app.app), dim),
                    ]));
                    lines.push(Line::styled(format!("       {}", app.about), dim));
                }
            }
        }
        if let Some(identity) = h.identity.as_ref().filter(|i| !i.user.is_empty()) {
            let others: Vec<&str> = identity
                .accounts
                .iter()
                .map(String::as_str)
                .filter(|a| *a != identity.user)
                .collect();
            lines.push(Line::from(""));
            lines.push(Line::styled(
                match others.is_empty() {
                    true => "  s signs in as another account   o signs out".to_string(),
                    false => format!("  Also in this terminal's vault: {}.   s signs in as another   o signs out", others.join(", ")),
                },
                dim,
            ));
        }
        lines.push(Line::from(""));
        lines.push(Line::styled(
            format!("  {}", h.message),
            Style::new().fg(Color::Yellow),
        ));
        screen.draw(|frame| {
            let area = frame.area();
            for (first, count, key) in hits {
                let (first, count) = (first as u16, count as u16);
                if first < area.height {
                    term::hit(
                        ratatui::layout::Rect::new(
                            area.x,
                            area.y + first,
                            area.width,
                            count.min(area.height - first),
                        ),
                        key,
                    );
                }
            }
            frame.render_widget(Paragraph::new(lines), area)
        });
        h.screen = Some(screen);
    });
}

/// The cards, read again. One read in flight; the newest wins.
async fn load_cards() {
    let watcher = CARDS.with(Watcher::clone);
    let _ = watcher
        .run(|| async {
            let cards = plugin().cards(Page::first(50)).await?;
            with(|h| {
                h.cards = cards.edges.into_iter().map(|e| e.node).collect();
                h.since_read = 0;
            });
            Ok(())
        })
        .await;
    redraw();
}

/// Everything the page shows, from the client and from the plugin.
async fn load() -> Result<()> {
    let identity = term::ask_client().identity().await?;
    let apps = term::ask_client().apps().await?;
    let network = plugin().network().await?;
    let names: Vec<String> = apps.iter().map(|app| app.name.clone()).collect();
    with(|h| {
        h.identity = Some(identity);
        h.apps = apps;
        h.block = network.block;
        h.live = network.live;
        h.selected = h.selected.min(h.rows().len().saturating_sub(1));
    });
    term::client().hint(with(|h| h.hint()).to_string());
    redraw();
    plugin().watch(names).await?;
    load_cards().await;
    // Which of the network's apps are installed: nobody signed in, none.
    // A network that does not say leaves the list as it was.
    if let Ok(apps) = plugin().apps(Page::first(50)).await {
        with(|h| h.network_apps = apps.edges.into_iter().map(|e| e.node).collect());
        redraw();
    }
    Ok(())
}

fn act(row: Row) {
    match row {
        Row::SignIn => term::client().sign_in(String::new()),
        Row::Create => with(|h| {
            h.message = "Accounts are made in the browser, with a passkey: open this network's page there and create one; then choose Sign in here, with your browser.".to_string();
        }),
        Row::App(i) => {
            if let Some(app) = with(|h| h.apps.get(i).map(|app| app.name.clone())) {
                term::client().open(app);
            }
        }
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|h| match &mut h.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                h.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        // Brought to the front again: which apps are open may have changed.
        if let Err(error) = load().await {
            with(|h| h.message = error.text().to_string());
        }
        let _ = first;
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let rows = with(|h| h.rows());
        with(|h| h.message.clear());
        match key.code.as_str() {
            // (Esc does nothing here: this is where Esc leads to. q leaves clpsi.)
            "q" => term::client().quit(),
            "Up" | "k" => with(|h| h.selected = h.selected.saturating_sub(1)),
            "Down" | "j" => {
                with(|h| h.selected = (h.selected + 1).min(rows.len().saturating_sub(1)))
            }
            "Enter" => {
                if let Some(row) = with(|h| rows.get(h.selected).cloned()) {
                    act(row);
                }
            }
            "s" => term::client().sign_in(String::new()),
            "o" if with(|h| h.signed_in()) => term::client().sign_out(),
            code => {
                let count = with(|h| h.apps.len());
                if let Some(n) = code
                    .chars()
                    .next()
                    .and_then(|c| c.to_digit(10))
                    .filter(|n| *n >= 1 && *n as usize <= count)
                {
                    act(Row::App(n as usize - 1));
                }
            }
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

impl EventsHandler for View {
    async fn head_changed(&self, block: u32, live: bool) -> Result<()> {
        // (The cards are not read here: the plugin says `cards_changed`
        // when one changed, and only then are they read again.)
        with(|h| {
            h.block = block;
            h.live = live;
        });
        redraw();
        Ok(())
    }

    async fn cards_changed(&self) -> Result<()> {
        load_cards().await;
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
