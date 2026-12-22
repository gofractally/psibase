//! The landing page on a terminal: `www`'s `/cli/cli.wasm`.
//!
//! What `clpsi` opens when it is started with no app, and what F1 comes
//! back to. Signed out: the network, its head block ticking, "Sign in"
//! and "Create an account", and the apps there are. Signed in: the user's
//! apps as cards, each as its own client plugin describes itself.
//!
//! EVERY APP CAN BE OPENED, however many there are: by ↑↓ and Enter, by a
//! press anywhere on its card, and by its number (a number another one
//! begins with, "1" of eleven, waits a moment for the next digit; Enter
//! takes it at once). The apps are in one order in every run ([`ordered`]).
//! The list scrolls with the selection; the network and who is signed in
//! above it, and signing in as another account, the settings and signing
//! out below it, are always on the screen.
//!
//! Like every view it holds no logic and talks to its own app's plugin
//! only. Four things are the CLIENT's and it asks the client for them:
//! which apps can be opened here (`apps`), opening one (`open`), signing
//! in, out or as somebody else (`sign_in`, `sign_out`, `switch_to`): a
//! view draws no sign-in and sees no key; and the person's settings
//! (`settings`): the client's own screen, of which a view is told nothing.

use psibase_client_plugin::term::{
    self,
    numbered::{self, meant, scrolled, Meant},
    view::ApiHandler as ViewHandler,
    AppEntry, Identity, Key, Mouse, Screen,
};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use www_client_api::{self as api, events::ApiHandler as EventsHandler};

#[derive(Clone, Debug, PartialEq)]
enum Row {
    SignIn,
    Create,
    App(usize),
}

/// The rows PageUp and PageDown move by.
const PAGE: usize = 5;

#[derive(Default)]
struct Home {
    screen: Option<Screen>,
    /// The view's region, in cells.
    size: (u16, u16),
    identity: Option<Identity>,
    block: u32,
    live: bool,
    /// The apps that can be opened here, IN THE ORDER SHOWN ([`ordered`]):
    /// an app's number is its place in this list, plus one.
    apps: Vec<AppEntry>,
    cards: Vec<api::AppCard>,
    /// The network's apps that are installed here, as the plugin has them
    /// (gofractally/psibase#2438): the same list the web page shows.
    network_apps: Vec<api::NetworkApp>,
    selected: usize,
    message: String,
    /// Blocks heard since the cards were last read.
    since_read: u32,
    /// The digits of an app's number typed so far, while a longer number
    /// is still possible ("1" of eleven apps).
    typed: String,
    /// The first line of the list that is shown (the list scrolls; what
    /// is above and below it does not).
    offset: usize,
    /// Lines scrolled past the last app, to read what follows the apps.
    past: usize,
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

/// THE ORDER OF THE APPS: the one list's (`psibase_client_plugin::apps`,
/// which the web landing page and the dock read too), then the apps that
/// list does not name, by their account's name. It does not depend on the
/// order the client gives them in, so it is the same in every run.
fn ordered(apps: Vec<AppEntry>) -> Vec<AppEntry> {
    pcp::apps::in_order(apps, |app| app.name.as_str())
}

/// `text` in lines of at most `width` characters, cut between words.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// What is drawn: the lines, top to bottom, and what of them can be
/// pointed at (a region and the key it stands for).
struct Drawn {
    lines: Vec<Line<'static>>,
    hits: Vec<(Rect, String)>,
    /// Where the list is scrolled to, as drawn.
    offset: usize,
    past: usize,
}

const SIGN_IN_AS_ANOTHER: &str = "s signs in as another account";
const SETTINGS: &str = "t settings";
const SIGN_OUT: &str = "o signs out";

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
    /// The keys, for the client's bar, in as many words as a region of
    /// `cols` has room for beside the client's own corner: a hint that
    /// does not fit would be cut.
    fn hint(&self, cols: u16) -> &'static str {
        match (self.signed_in(), cols) {
            (true, 106..) => {
                "↑↓ Enter, or a number: open an app   s another account   t settings   o sign out   q quit"
            }
            (true, 90..) => {
                "↑↓ Enter or a number: open   s account   t settings   o sign out   q quit"
            }
            (true, 78..) => "↑↓ Enter or a number: open   s   t   o sign out   q quit",
            // (No room for one key more: the page's own line under the list says it.)
            (true, _) => "↑↓ Enter: open   s   o sign out   q quit",
            (false, 71..) => "↑↓ and Enter: choose   s sign in   t settings   q quit",
            (false, _) => "↑↓ and Enter: choose   s sign in   q quit",
        }
    }
    fn card(&self, app: &str) -> Option<&api::AppCard> {
        self.cards.iter().find(|card| card.app == app)
    }
    /// What the app is called: the one list's name (the same as in the
    /// dock), else what the app's own card says, else its account's name.
    /// The account's name is not shown beside a name: a person reads the name.
    fn title(&self, app: &str) -> String {
        pcp::apps::of(app)
            .map(|a| a.name.to_string())
            .or_else(|| self.card(app).map(|c| c.title.clone()))
            .unwrap_or_else(|| app.to_string())
    }
    fn select_app(&mut self, place: usize) {
        if let Some(row) = self.rows().iter().position(|row| *row == Row::App(place)) {
            self.selected = row;
            self.past = 0;
        }
    }
    /// The selection one row up or down. Past the last app, Down scrolls
    /// on through what follows the apps, and Up comes back the same way.
    fn step(&mut self, down: bool) {
        let last = self.rows().len().saturating_sub(1);
        match down {
            true if self.selected < last => self.selected += 1,
            true => self.past += 1,
            false if self.past > 0 => self.past -= 1,
            false => self.selected = self.selected.saturating_sub(1),
        }
    }

    /// The whole screen for a region of `cols` by `rows` cells.
    ///
    /// THREE PARTS. The top (the network, who is signed in, the head, and
    /// signed out "Sign in" and "Create an account") and the bottom (the
    /// accounts of the vault, signing in as another and signing out, and
    /// what the view has to say) are always shown. The LIST between them
    /// (the apps as cards, then the network's other apps) scrolls so that
    /// the selected app is shown.
    fn compose(&self, cols: u16, rows: u16) -> Drawn {
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let dim = Style::new().fg(Color::DarkGray);
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let all = self.rows();
        let selected = all.get(self.selected);
        let mark = |row: &Row| if selected == Some(row) { "▸" } else { " " };
        let style = |row: &Row| {
            if selected == Some(row) {
                bold
            } else {
                Style::new()
            }
        };
        let network = self
            .identity
            .as_ref()
            .map(|i| i.network.clone())
            .unwrap_or_default();
        let mut hits: Vec<(Rect, String)> = Vec::new();

        // THE TOP.
        let block = match (self.block, self.live) {
            (0, _) => Span::styled("connecting to the network…", dim),
            (block, true) => Span::styled(format!("block #{block}"), Style::new().fg(Color::Green)),
            (block, false) => Span::styled(
                format!("block #{block} (not live now)"),
                Style::new().fg(Color::Yellow),
            ),
        };
        let who = match self.identity.as_ref().map(|i| i.user.as_str()) {
            None => "…".to_string(),
            Some("") => "a psibase network".to_string(),
            Some(user) => format!("signed in as {user}"),
        };
        let mut top = vec![
            Line::styled(network.clone(), head),
            Line::from(vec![Span::raw(format!("  {who}   ·   ")), block]),
            Line::from(""),
        ];
        let mut heading = None;
        if self.identity.is_some() && !self.signed_in() {
            hits.push((Rect::new(0, top.len() as u16, cols, 1), "s".to_string()));
            top.push(Line::styled(
                format!("{} Sign in", mark(&Row::SignIn)),
                style(&Row::SignIn),
            ));
            hits.push((
                Rect::new(0, top.len() as u16, cols, 1),
                "create".to_string(),
            ));
            top.push(Line::styled(
                format!("{} Create an account", mark(&Row::Create)),
                style(&Row::Create),
            ));
            top.push(Line::from(""));
            heading = Some("Apps on this network");
        } else if self.signed_in() {
            heading = Some("Your apps");
        }

        // THE BOTTOM.
        let mut bottom: Vec<Line<'static>> = Vec::new();
        // (Where in the bottom the line of `s` and `o` is.)
        let mut keys_line = None;
        if let Some(identity) = self.identity.as_ref().filter(|i| !i.user.is_empty()) {
            let others: Vec<&str> = identity
                .accounts
                .iter()
                .map(String::as_str)
                .filter(|a| *a != identity.user)
                .collect();
            bottom.push(Line::from(""));
            if !others.is_empty() {
                bottom.push(Line::styled(
                    format!("  Also in this terminal's vault: {}.", others.join(", ")),
                    dim,
                ));
            }
            keys_line = Some(bottom.len());
            bottom.push(Line::styled(
                format!("  {SIGN_IN_AS_ANOTHER}   {SETTINGS}   {SIGN_OUT}"),
                dim,
            ));
        }
        let said = wrapped(&self.message, (cols as usize).saturating_sub(2).max(1));
        if !said.is_empty() {
            bottom.push(Line::from(""));
        }
        for line in said.into_iter().take(4) {
            bottom.push(Line::styled(
                format!("  {line}"),
                Style::new().fg(Color::Yellow),
            ));
        }

        // THE LIST: every app's card, and where it begins.
        let mut list: Vec<Line<'static>> = Vec::new();
        let mut cards: Vec<(usize, usize)> = Vec::new();
        if self.identity.is_some() && self.apps.is_empty() {
            list.push(Line::styled(
                "  No app with a view for a terminal was found.",
                dim,
            ));
        }
        // (The numbers are as wide as the longest: the names stay in a column.)
        let digits = self.apps.len().to_string().len();
        let indent = " ".repeat(digits + 6);
        for (i, app) in self.apps.iter().enumerate() {
            let row = Row::App(i);
            let first = list.len();
            let open = if app.open {
                "open, live in the background"
            } else {
                ""
            };
            list.push(Line::from(vec![
                Span::styled(
                    format!(
                        "{} {:>digits$}  {:<14}",
                        mark(&row),
                        i + 1,
                        self.title(&app.name)
                    ),
                    style(&row),
                ),
                Span::styled(open.to_string(), dim),
            ]));
            if let Some(card) = self.card(&app.name) {
                for line in &card.lines {
                    list.push(Line::from(format!("{indent}{line}")));
                }
                if !card.notice.is_empty() {
                    list.push(Line::styled(
                        format!("{indent}⚑ {}", card.notice),
                        Style::new().fg(Color::Yellow),
                    ));
                }
            }
            cards.push((first, list.len() - first));
        }
        // The network's apps that are not in the list above (no view for a
        // terminal, or not opened here yet): said, with where they are.
        if self.signed_in() {
            let more: Vec<&api::NetworkApp> = self
                .network_apps
                .iter()
                .filter(|app| !self.apps.iter().any(|mine| mine.name == app.app))
                .collect();
            if !more.is_empty() {
                list.push(Line::from(""));
                list.push(Line::styled("Also on this network", head));
                for app in more {
                    list.push(Line::from(vec![
                        Span::raw(format!("     {:<14}", app.name)),
                        Span::styled(format!("{}.{network}", app.app), dim),
                    ]));
                    list.push(Line::styled(format!("       {}", app.about), dim));
                }
            }
        }

        // THE ROOM FOR THE LIST: what the top, the heading and the bottom
        // leave. A region too low for all of it gives up its empty lines.
        let rows = rows as usize;
        let fixed = |top: &[Line], bottom: &[Line]| top.len() + heading.iter().len() + bottom.len();
        if rows < fixed(&top, &bottom) + 3 {
            top.retain(|line| line.width() > 0);
            bottom.retain(|line| line.width() > 0);
            keys_line = bottom
                .iter()
                .position(|line| line.to_string().contains(SIGN_OUT));
        }
        let height = rows.saturating_sub(fixed(&top, &bottom)).max(1);

        // WHERE THE LIST IS SCROLLED TO: the selected app's card is shown;
        // with a row of the top selected, the list's beginning.
        let total = list.len();
        let most = total.saturating_sub(height);
        let (mut offset, mut past) = (0, 0);
        if let Some(Row::App(i)) = selected {
            let (start, len) = cards[*i];
            offset = scrolled(self.offset, start, len, total, height);
            // Past the last app: on through what follows the apps.
            if *i + 1 == self.apps.len() {
                past = self.past.min(most.saturating_sub(offset));
                offset += past;
            }
        }
        // An app is shown where its NAME is on the screen (its card's first
        // line). A list that begins inside a card shows that card's last
        // lines without its name: that app is above, and is not counted.
        let shown = |(start, _): &(usize, usize)| *start >= offset && *start < offset + height;

        let mut lines = top;
        if let Some(heading) = heading {
            let mut spans = vec![Span::styled(heading, head)];
            // What of the apps is shown, when it is not all of them.
            if total > height && !cards.is_empty() {
                let first = cards.iter().position(shown);
                let last = cards.iter().rposition(shown);
                let note = match (first, last) {
                    (Some(first), Some(last)) => format!(
                        "   {}",
                        numbered::shown(first, last, cards.len(), offset > 0, offset < most)
                    ),
                    _ => format!("   {} apps", cards.len()),
                };
                spans.push(Span::styled(note, dim));
            }
            lines.push(Line::from(spans));
        }
        let list_top = lines.len();
        // The whole card opens the app, as its number does: every app's.
        for (i, (start, len)) in cards.iter().enumerate() {
            let from = (*start).max(offset);
            let to = (start + len).min(offset + height);
            if from < to {
                hits.push((
                    Rect::new(
                        0,
                        (list_top + from - offset) as u16,
                        cols,
                        (to - from) as u16,
                    ),
                    format!("row:{i}"),
                ));
            }
        }
        lines.extend(list.into_iter().skip(offset).take(height));
        // The bottom is at the bottom of the region when the list fills
        // it, and right under the list when the list is short.
        if total > height {
            lines.resize(list_top + height, Line::from(""));
        }
        if let Some(line) = keys_line {
            // (Each is pressed where it is said.)
            let y = (lines.len() + line) as u16;
            let mut x = 2;
            for (words, key) in [(SIGN_IN_AS_ANOTHER, "s"), (SETTINGS, "t"), (SIGN_OUT, "o")] {
                let width = words.chars().count() as u16;
                hits.push((Rect::new(x, y, width, 1), key.to_string()));
                x += width + 3;
            }
        }
        lines.extend(bottom);
        Drawn {
            lines,
            hits,
            offset,
            past,
        }
    }
}

fn redraw() {
    with(|h| {
        let Some(mut screen) = h.screen.take() else {
            return;
        };
        let drawn = h.compose(h.size.0, h.size.1);
        h.offset = drawn.offset;
        h.past = drawn.past;
        screen.draw(|frame| {
            let area = frame.area();
            for (at, key) in drawn.hits {
                let at = Rect::new(area.x + at.x, area.y + at.y, at.width, at.height);
                let at = at.intersection(area);
                if at.width > 0 && at.height > 0 {
                    term::hit(at, key);
                }
            }
            frame.render_widget(Paragraph::new(drawn.lines), area)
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
    // The apps in the order shown, whatever order the client has them in.
    let apps = ordered(apps);
    let names: Vec<String> = apps.iter().map(|app| app.name.clone()).collect();
    with(|h| {
        // (The selection stays on the app it was on.)
        let was = match h.rows().get(h.selected) {
            Some(Row::App(i)) => h.apps.get(*i).map(|app| app.name.clone()),
            _ => None,
        };
        h.identity = Some(identity);
        h.apps = apps;
        if let Some(place) = was.and_then(|was| h.apps.iter().position(|app| app.name == was)) {
            h.select_app(place);
        }
        h.block = network.block;
        h.live = network.live;
        h.selected = h.selected.min(h.rows().len().saturating_sub(1));
    });
    term::client().hint(with(|h| h.hint(h.size.0)).to_string());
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

/// The moment a typed number waited for its next digit is over
/// ([`term::TICK`], which the view asked for with `wake`): it is taken as
/// it is. (Any key in between took the wake back, and what was typed.)
fn tick() {
    let waited = with(|h| {
        let place = std::mem::take(&mut h.typed).parse::<usize>().ok()?;
        h.message.clear();
        (1..=h.apps.len()).contains(&place).then(|| place - 1)
    });
    if let Some(place) = waited {
        act(Row::App(place));
        redraw();
    }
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
        with(|h| {
            h.size = (cols, rows);
            match &mut h.screen {
                Some(screen) => screen.resize(cols, rows),
                None => h.screen = Some(Screen::new(cols, rows)),
            }
        });
        redraw();
        // Brought to the front again: which apps are open may have changed.
        if let Err(error) = load().await {
            with(|h| h.message = error.text().to_string());
        }
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        // What was typed of a number ends with any key that is not a digit.
        let (count, means) = with(|h| {
            h.message.clear();
            let count = h.apps.len();
            (count, meant(&mut h.typed, code, count))
        });
        match (code, means) {
            (_, Meant::Open(place)) => {
                with(|h| h.select_app(place));
                act(Row::App(place));
            }
            (_, Meant::Wait(place)) => {
                with(|h| {
                    h.select_app(place);
                    h.message = numbered::waiting(&h.typed, &h.title(&h.apps[place].name), count);
                });
                // (A view has no clock: the client wakes it, once.)
                term::client().wake(numbered::WAIT_MS);
            }
            // (Esc does nothing here: this is where Esc leads to. q leaves clpsi.)
            ("q", _) => term::client().quit(),
            ("Up" | "k", _) => with(|h| h.step(false)),
            ("Down" | "j", _) => with(|h| h.step(true)),
            ("PageUp", _) => with(|h| (0..PAGE).for_each(|_| h.step(false))),
            ("PageDown", _) => with(|h| (0..PAGE).for_each(|_| h.step(true))),
            ("Home", _) => with(|h| {
                h.selected = 0;
                h.past = 0;
            }),
            ("End", _) => with(|h| h.selected = h.rows().len().saturating_sub(1)),
            ("Enter", _) => {
                if let Some(row) = with(|h| h.rows().get(h.selected).cloned()) {
                    act(row);
                }
            }
            ("s", _) => term::client().sign_in(String::new()),
            // (The client's own screen, asked for and not waited for: a client that does not
            // know the call says nothing back, and the key does nothing there.)
            ("t", _) => term::client().settings(),
            ("o", _) if with(|h| h.signed_in()) => term::client().sign_out(),
            // (A press on "Create an account".)
            ("create", _) => {
                with(|h| {
                    h.selected = h
                        .rows()
                        .iter()
                        .position(|row| *row == Row::Create)
                        .unwrap_or(0)
                });
                act(Row::Create);
            }
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        // The wheel moves the selection, and the list with it.
        match mouse.kind.as_str() {
            "scroll-up" => with(|h| h.step(false)),
            "scroll-down" => with(|h| h.step(true)),
            _ => return Ok(()),
        }
        redraw();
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
        if m.from == pcp::envelope::HOST && m.method == term::TICK {
            tick();
            Ok(Vec::new())
        } else if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            api::events::api_dispatch(&View, &m.method, &m.body).await
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<AppEntry> {
        names
            .iter()
            .map(|name| AppEntry {
                name: name.to_string(),
                open: false,
            })
            .collect()
    }

    /// Eleven apps, as a client gives them: in no order of anybody's.
    const ELEVEN: [&str; 11] = [
        "shop", "profiles", "tokens", "future", "bridge", "mining", "relay", "contacts", "ipfs",
        "invite", "favor",
    ];

    fn card(app: &str, lines: &[&str]) -> api::AppCard {
        api::AppCard {
            app: app.to_string(),
            title: app.to_string(),
            lines: lines.iter().map(|line| line.to_string()).collect(),
            notice: String::new(),
            described: true,
        }
    }

    /// alice's landing page with these apps; three of them say something on their cards.
    fn home(names: &[&str]) -> Home {
        Home {
            identity: Some(Identity {
                user: "alice".to_string(),
                network: "net.example".to_string(),
                accounts: vec!["alice".to_string(), "bob".to_string()],
            }),
            block: 7,
            live: true,
            apps: ordered(entries(names)),
            cards: vec![
                api::AppCard {
                    app: "tokens".to_string(),
                    title: "Wallet".to_string(),
                    lines: vec!["psi 100.0000".to_string(), "2 tokens".to_string()],
                    notice: "1 payment waits for you".to_string(),
                    described: true,
                },
                card("ipfs", &["3 files", "1.2 MB of 5 MB"]),
                card("mining", &["mining now", "3 shares", "psi 1.25 paid"]),
            ],
            ..Home::default()
        }
    }

    fn text(drawn: &Drawn) -> Vec<String> {
        drawn.lines.iter().map(|line| line.to_string()).collect()
    }

    fn names(apps: &[AppEntry]) -> Vec<&str> {
        apps.iter().map(|app| app.name.as_str()).collect()
    }

    #[test]
    fn the_apps_are_in_the_one_lists_order_whatever_order_the_client_gives_them_in() {
        let expected = [
            "tokens", "bridge", "relay", "ipfs", "favor", "mining", "contacts", "profiles",
            "invite", "future", "shop",
        ];
        assert_eq!(names(&ordered(entries(&ELEVEN))), expected);
        // The two apps the list does not name, given the other way round
        // (what differed between two runs of clpsi), and everything reversed.
        let mut other = ELEVEN.to_vec();
        other.swap(0, 3);
        assert_eq!(names(&ordered(entries(&other))), expected);
        other.reverse();
        assert_eq!(names(&ordered(entries(&other))), expected);
        // The order is the one list's own, not the alphabet's.
        let listed: Vec<&str> = pcp::apps::all().map(|app| app.account).collect();
        let all = ordered(entries(&listed.iter().rev().copied().collect::<Vec<_>>()));
        assert_eq!(names(&all), listed);
    }

    #[test]
    fn the_hint_names_signing_out_and_quitting_whole_at_every_width() {
        let h = home(&ELEVEN);
        // What the client's bar leaves a hint beside its own corner
        // (" Ctrl-C leaves", and the margins): the region's width less 17.
        for cols in [60u16, 78, 80, 99, 100, 120, 200] {
            let hint = h.hint(cols);
            assert!(hint.chars().count() + 17 <= cols as usize, "{cols}: {hint}");
            assert!(
                hint.contains("o sign out") && hint.ends_with("q quit"),
                "{cols}: {hint}"
            );
        }
        assert!(
            h.hint(120).contains("or a number: open an app") && h.hint(80).contains("or a number")
        );
    }

    #[test]
    fn the_hint_names_the_settings_key_where_there_is_room_for_it() {
        // (As the test above: a hint has the region's width less 17.)
        let said = |h: &Home, cols: u16| {
            let hint = h.hint(cols);
            assert!(hint.chars().count() + 17 <= cols as usize, "{cols}: {hint}");
            hint
        };
        // Signed in: in words from 90 columns, the letter from 78, and below that the hint as it was.
        let mut h = home(&ELEVEN);
        assert_eq!(
            [106u16, 105, 90, 89, 78, 77].map(|cols| said(&h, cols)),
            [
                "↑↓ Enter, or a number: open an app   s another account   t settings   o sign out   q quit",
                "↑↓ Enter or a number: open   s account   t settings   o sign out   q quit",
                "↑↓ Enter or a number: open   s account   t settings   o sign out   q quit",
                "↑↓ Enter or a number: open   s   t   o sign out   q quit",
                "↑↓ Enter or a number: open   s   t   o sign out   q quit",
                "↑↓ Enter: open   s   o sign out   q quit"
            ]
        );
        // Signed out: where there is room.
        h.identity.as_mut().unwrap().user.clear();
        assert_eq!(
            [71u16, 70].map(|cols| said(&h, cols)),
            [
                "↑↓ and Enter: choose   s sign in   t settings   q quit",
                "↑↓ and Enter: choose   s sign in   q quit"
            ]
        );
    }

    /// `t` ASKS THE CLIENT FOR ITS SETTINGS SCREEN AND WAITS FOR NOTHING: a
    /// notification with no argument. So with a client from before the call
    /// (which refuses it, and tells a notification's refusal to nobody) the
    /// key does nothing: the view is done with the key at once either way.
    #[test]
    fn t_asks_the_client_for_its_settings_screen_and_waits_for_no_answer() {
        use std::future::Future;
        use std::task::{Context, Poll, Waker};
        pcp::rt::testing::reset();
        with(|h| *h = home(&ELEVEN));
        let key = View.key(Key {
            code: "t".to_string(),
            ctrl: false,
            alt: false,
        });
        let done = std::pin::pin!(key).poll(&mut Context::from_waker(Waker::noop()));
        let sent: Vec<(String, String, u64)> = pcp::rt::testing::sent()
            .into_iter()
            .map(|e| (e.to, e.method, e.request))
            .collect();
        assert_eq!(
            (matches!(done, Poll::Ready(Ok(()))), sent),
            (true, vec![("host".to_string(), "settings".to_string(), 0)])
        );
    }

    #[test]
    fn every_app_of_eleven_can_be_pressed_and_the_press_opens_that_app() {
        let mut h = home(&ELEVEN);
        for place in 0..h.apps.len() {
            h.select_app(place);
            let drawn = h.compose(80, 22);
            h.offset = drawn.offset;
            let lines = text(&drawn);
            // The line of the app's name, and the region over it.
            let title = format!("{:>2}  {}", place + 1, h.title(&h.apps[place].name));
            let y = lines
                .iter()
                .position(|line| line.contains(&title))
                .unwrap_or_else(|| {
                    panic!(
                        "app {} is not on the screen:\n{}",
                        place + 1,
                        lines.join("\n")
                    )
                });
            let key = drawn
                .hits
                .iter()
                .rev()
                .find(|(at, _)| (at.y..at.y + at.height).contains(&(y as u16)) && at.x == 0)
                .map(|(_, key)| key.clone());
            let mut typed = String::new();
            assert_eq!(
                key.map(|key| meant(&mut typed, &key, h.apps.len())),
                Some(Meant::Open(place)),
                "a press on app {}",
                place + 1
            );
        }
    }

    #[test]
    fn the_list_scrolls_with_the_selection_and_signing_out_stays_on_the_screen() {
        // 22 lines: what a view has of a terminal of 24. And lower ones.
        for rows in [22u16, 12, 7] {
            let mut h = home(&ELEVEN);
            let seen_top = text(&h.compose(80, rows));
            assert!(
                seen_top.iter().any(|line| line.contains("↓ more below")),
                "{rows}"
            );
            assert!(
                !seen_top.iter().any(|line| line.contains("↑ more above")),
                "{rows}"
            );
            // Down through every app, and up again.
            let places: Vec<usize> = (0..11).chain((0..11).rev()).collect();
            for place in places {
                h.select_app(place);
                let drawn = h.compose(80, rows);
                h.offset = drawn.offset;
                let lines = text(&drawn);
                let screen = lines.join("\n");
                assert!(
                    lines.len() <= rows as usize,
                    "{rows} rows, app {}:\n{screen}",
                    place + 1
                );
                let selected = format!("▸ {:>2}  {}", place + 1, h.title(&h.apps[place].name));
                assert!(
                    lines.iter().any(|line| line.starts_with(&selected)),
                    "{rows} rows: the selected app {} is not shown:\n{screen}",
                    place + 1
                );
                assert!(
                    lines[0].contains("net.example") && lines[1].contains("signed in as alice"),
                    "{screen}"
                );
                assert!(screen.contains("Your apps"), "{screen}");
                assert!(
                    screen.contains("s signs in as another account   t settings   o signs out"),
                    "{rows} rows, app {}: signing out is not on the screen:\n{screen}",
                    place + 1
                );
                // What is said is pressed where it is said.
                let y = lines
                    .iter()
                    .position(|line| line.contains(SIGN_OUT))
                    .unwrap() as u16;
                let at = |words: &str| lines[y as usize].find(words).unwrap() as u16;
                let hit = |x: u16| {
                    drawn
                        .hits
                        .iter()
                        .rev()
                        .find(|(at, _)| at.y == y && (at.x..at.x + at.width).contains(&x))
                        .map(|(_, key)| key.as_str())
                };
                let settings = (hit(at(SETTINGS)), hit(at(SETTINGS) + 9));
                assert_eq!(
                    (hit(2), settings, hit(at(SIGN_OUT))),
                    (Some("s"), (Some("t"), Some("t")), Some("o")),
                    "{screen}"
                );
            }
            // At the last app the list says there is more above and nothing below.
            h.select_app(10);
            let end = text(&h.compose(80, rows)).join("\n");
            assert!(
                end.contains("↑ more above") && !end.contains("↓ more below"),
                "{end}"
            );
        }
        // Everything fits: nothing is scrolled and nothing is said of it.
        let all = text(&home(&ELEVEN).compose(80, 40)).join("\n");
        assert!(
            !all.contains("more") && all.contains("11  shop") && all.contains(" 1  Wallet"),
            "{all}"
        );
    }

    #[test]
    fn past_the_last_app_down_reads_on_through_the_networks_other_apps() {
        let mut h = home(&ELEVEN);
        h.network_apps = vec![api::candidate("vserver"), api::candidate("cli")];
        h.select_app(10);
        let rows = 14;
        let drawn = h.compose(80, rows);
        (h.offset, h.past) = (drawn.offset, drawn.past);
        assert!(!text(&drawn).join("\n").contains("Terminal"));
        for _ in 0..20 {
            h.step(true);
            let drawn = h.compose(80, rows);
            (h.offset, h.past) = (drawn.offset, drawn.past);
        }
        let end = text(&h.compose(80, rows)).join("\n");
        assert!(
            end.contains("Also on this network")
                && end.contains("Terminal")
                && end.contains(SIGN_OUT),
            "{end}"
        );
        // And Up comes back the same way, to the last app, then the one before.
        for _ in 0..h.past {
            h.step(false);
        }
        assert_eq!((h.past, h.rows().get(h.selected)), (0, Some(&Row::App(10))));
        h.step(false);
        assert!(h.rows().get(h.selected) == Some(&Row::App(9)));
    }

    /// The numbers of the apps whose NAME is on these lines of the screen
    /// (a selected or plain mark, the number in its column, the name).
    fn named(lines: &[String]) -> Vec<usize> {
        lines
            .iter()
            .filter_map(|line| {
                let mut chars = line.chars();
                if !matches!(chars.next()?, '▸' | ' ') || chars.next()? != ' ' {
                    return None;
                }
                let number: String = chars.by_ref().take(2).collect();
                let rest: String = chars.collect();
                if !rest.starts_with("  ") || rest.starts_with("   ") {
                    return None;
                }
                number.trim().parse().ok()
            })
            .collect()
    }

    #[test]
    fn the_heading_counts_an_app_only_where_its_name_is_on_the_screen() {
        // A card has up to four lines, so the list can begin inside one:
        // its name is then scrolled off, and "1 to 11 of 11" beside "more
        // above" would say an app is shown that a person cannot see.
        let mut inside = 0;
        for rows in 7u16..=24 {
            let mut h = home(&ELEVEN);
            let places: Vec<usize> = (0..11).chain((0..11).rev()).collect();
            for place in places {
                h.select_app(place);
                let drawn = h.compose(80, rows);
                h.offset = drawn.offset;
                let lines = text(&drawn);
                let screen = lines.join("\n");
                let heading = lines
                    .iter()
                    .find(|line| line.contains("Your apps"))
                    .unwrap_or_else(|| panic!("{screen}"));
                if !heading.contains(" of 11") {
                    continue;
                }
                let seen = named(&lines);
                let (first, last) = (seen[0], seen[seen.len() - 1]);
                assert!(
                    heading.contains(&format!("   {first} to {last} of 11")),
                    "{rows} rows, app {}: the names on the screen are {first} to {last}:\n{screen}",
                    place + 1
                );
                // The list begins with a line of a card whose name is above it.
                let at = lines.iter().position(|line| line == heading).unwrap();
                if named(&lines[at + 1..at + 2]).is_empty() {
                    inside += 1;
                    assert!(heading.contains("↑ more above"), "{screen}");
                }
            }
        }
        assert!(
            inside > 0,
            "no list began inside a card: the case is not met"
        );
    }

    #[test]
    fn signed_out_sign_in_and_create_an_account_stay_above_the_list() {
        let mut h = home(&ELEVEN);
        h.identity.as_mut().unwrap().user.clear();
        h.selected = h.rows().len() - 1;
        let drawn = h.compose(80, 14);
        let lines = text(&drawn);
        let screen = lines.join("\n");
        assert!(
            lines.len() <= 14 && screen.contains("Sign in") && screen.contains("Create an account"),
            "{screen}"
        );
        assert!(
            screen.contains("Apps on this network") && screen.contains("▸ 11  shop"),
            "{screen}"
        );
        let key_at = |word: &str| {
            let y = lines.iter().position(|line| line.contains(word)).unwrap() as u16;
            drawn
                .hits
                .iter()
                .find(|(at, _)| at.y == y)
                .map(|(_, key)| key.as_str())
        };
        assert_eq!(
            (key_at("Sign in"), key_at("Create an account")),
            (Some("s"), Some("create"))
        );
    }
}
