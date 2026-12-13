//! Favor on a terminal: `favor`'s `/cli/cli.wasm`, which `clpsi` runs.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The screens: the people the signed-in account has a
//! tie with (each with its figures), one of them in full, what was
//! recorded (the newest first), the requests the account made, its
//! settings, and the forms: extending (changing, ending) good will,
//! recording a favor somebody showed you (a quote first, then a yes),
//! recording a favor returned, making a request.
//!
//! It asks its own app's plugin and nothing else, holds no logic of its
//! own, and says what a command answered in the plugin's sentence.

use favor_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

/// The rows one read asks for.
pub const PAGE: u32 = 25;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The people the account has a tie with.
    #[default]
    People,
    /// One of them: the row of that number.
    One(usize),
    History,
    Requests,
    Settings,
    /// A form is being filled in.
    Form(Form),
    /// A quote waits for a yes.
    Quoted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Extend,
    Favor,
    Return,
    Request,
}

impl Form {
    fn title(self) -> &'static str {
        match self {
            Form::Extend => "Extend good will",
            Form::Favor => "Record a favor somebody showed you",
            Form::Return => "Record a favor returned",
            Form::Request => "New request",
        }
    }
    fn labels(self) -> &'static [&'static str] {
        match self {
            Form::Extend => &[
                "Person",
                "Symbol",
                "Good will (0 ends it)",
                "You keep (millionths)",
                "Pass favors on (y/n)",
            ],
            Form::Favor => &[
                "Who showed you the favor",
                "Symbol",
                "Amount",
                "Note",
                "Request secret (if any)",
            ],
            Form::Return => &["Who returned the favor", "Symbol", "Amount"],
            Form::Request => &[
                "Symbol",
                "Amount (0: any)",
                "Good for (days)",
                "For (account, or empty)",
            ],
        }
    }
    fn about(self) -> &'static str {
        match self {
            Form::Extend => "Good will is how much favor you are willing to show somebody before any comes back. It is yours alone to set, and it binds nobody.",
            Form::Favor => "Somebody did something for you: put it on record. A way is looked for first (directly, or by way of people who pass favors on), and shown to you before anything is recorded.",
            Form::Return => "Somebody you have shown favors returned one, outside this app: put it on record. It lowers the favors you have shown them, and cannot be more than those.",
            Form::Request => "A request lets one favor you showed somebody be recorded by whoever holds its secret, once, until it runs out.",
        }
    }
}

/// What waits for `y`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Confirm {
    /// Ending the good will extended to a person in a symbol.
    End(String, String),
    Revoke(String),
}

#[derive(Default)]
struct Ui {
    screen: Option<Screen>,
    mode: Mode,
    /// The plugin answered once: an empty list is "none", not "not known".
    loaded: bool,
    ties: Vec<api::Tie>,
    /// Where the next page of each list begins; none: it has no more.
    more_ties: Option<String>,
    selected: usize,
    entries: Vec<api::Entry>,
    more_entries: Option<String>,
    /// The first entry of the history that is shown.
    scroll: usize,
    requests: Vec<api::Request>,
    more_requests: Option<String>,
    chosen_request: usize,
    settings: Option<api::Settings>,
    fields: Vec<String>,
    focus: usize,
    /// The quote that waits for a yes, and the note it will carry.
    quote: Option<(api::Quote, String)>,
    /// The request this screen just made: its secret is shown from here.
    made: Option<api::Made>,
    confirm: Option<Confirm>,
    busy: bool,
    hint: &'static str,
    message: String,
    failed: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

/// A command: it ends when the person approved it and the chain answered.
fn command() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

const HINT_PEOPLE: &str = "Enter: show   e: extend good will   f: record a favor   t: a favor returned   h: history   q: requests   s: settings   m: more   r: read again   Esc: leave";
const HINT_ONE: &str = "e: change good will   x: end it   f: record a favor they showed you   t: record a favor returned   Esc: back";
const HINT_HISTORY: &str = "Up, Down: scroll   m: older   r: read again   Esc: back";
const HINT_REQUESTS: &str = "n: new request   v: revoke   m: more   r: read again   Esc: back";
const HINT_SETTINGS: &str = "o: requests only, on or off   r: read again   Esc: back";
const HINT_FORM: &str = "type   Tab: next   Enter: go on   Esc: back";
const HINT_QUOTED: &str = "y: record it   Esc: back";

pub const NO_PEOPLE: &str =
    "Nobody yet. e extends somebody good will; f records a favor somebody showed you.";
pub const BALANCE: &str = "Favors should balance out: nothing here is a claim on anybody.";

// ---------------------------------------------------------------- words

/// Seconds since 1970 as a day and a time, in UTC (a view has no time zone): "2026-12-17 14:05 UTC".
pub fn when(seconds: u32) -> String {
    let (days, rest) = (seconds as i64 / 86400, seconds % 86400);
    // The civil date of a day's number (days since 1970-01-01).
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// What stands between you and a person, in a sentence.
pub fn standing(tie: &api::Tie) -> String {
    let (peer, symbol) = (&tie.peer, &tie.symbol);
    if tie.shown_to_you != "0" {
        format!(
            "Favor @{peer} showed you: {} {symbol}. Return the favor when you can.",
            tie.shown_to_you
        )
    } else if tie.shown_by_you != "0" {
        format!(
            "Favors you have shown @{peer}: {} {symbol}. @{peer} can return the favor.",
            tie.shown_by_you
        )
    } else {
        format!("You and @{peer} are even in {symbol}.")
    }
}

/// A history entry, in a sentence.
pub fn told(entry: &api::Entry) -> String {
    let (amount, symbol, peer) = (&entry.amount, &entry.symbol, &entry.peer);
    match entry.kind.as_str() {
        api::kind::SHOWN_TO_YOU => format!("@{peer} showed you a favor of {amount} {symbol}"),
        api::kind::SHOWN_BY_YOU => format!("You showed @{peer} a favor of {amount} {symbol}"),
        api::kind::PASSED_ON => format!("A favor of {amount} {symbol} went by way of you, from @{} to @{}; you kept {}", entry.from, entry.to, entry.earned),
        api::kind::RETURN_RECORDED => format!("You recorded that @{peer} returned a favor of {amount} {symbol}"),
        api::kind::RETURNED => format!("@{peer} recorded that you returned a favor of {amount} {symbol}"),
        api::kind::INVITE_SHOWN_TO_YOU => format!("@{peer} invited you: the fuel and the welcome gift your account began with, a favor of {amount} {symbol}"),
        api::kind::INVITE_SHOWN_BY_YOU => format!("You invited @{peer}: the fuel and the welcome gift, a favor of {amount} {symbol}"),
        _ => format!("{amount} {symbol} with @{peer}"),
    }
}

fn state_of(request: &api::Request, now: u32) -> &'static str {
    if request.revoked {
        "revoked"
    } else if request.used {
        "used"
    } else if now != 0 && request.expires_at < now {
        "ran out"
    } else {
        "open"
    }
}

// -------------------------------------------------------------- drawing

/// How many lines stand above the first row of a list.
const LIST_TOP: u16 = 4;
/// How many lines below the rows are kept for what was said.
const SAID_ROOM: u16 = 4;

fn hint_of(mode: Mode) -> &'static str {
    match mode {
        Mode::People => HINT_PEOPLE,
        Mode::One(_) => HINT_ONE,
        Mode::History => HINT_HISTORY,
        Mode::Requests => HINT_REQUESTS,
        Mode::Settings => HINT_SETTINGS,
        Mode::Form(_) => HINT_FORM,
        Mode::Quoted => HINT_QUOTED,
    }
}

fn redraw() {
    with(|ui| {
        let hint = hint_of(ui.mode);
        if ui.screen.is_some() && ui.hint != hint {
            ui.hint = hint;
            term::client().hint(hint.to_string());
        }
        let Some(mut screen) = ui.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let said = Line::styled(format!("  {}", ui.message), Style::new().fg(if ui.failed { Color::LightRed } else { Color::Green }));
            let mut lines = Vec::new();
            let mut cursor = None;
            // A list: its rows are one line each, and what was said is shown whole below them.
            let mut list = false;
            let room = area.height.saturating_sub(LIST_TOP + SAID_ROOM).max(1) as usize;
            match ui.mode {
                Mode::People => {
                    list = true;
                    lines.push(Line::styled("Favor", head));
                    lines.push(Line::styled(format!("  The people you have a tie with. {BALANCE}"), dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(
                        format!("  {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>13} {:>13}", "Person", "Symbol", "Showed you", "You showed", "You extend", "They extend", "Can flow to you", "Can flow back"),
                        dim,
                    ));
                    let first = (ui.selected + 1).saturating_sub(room);
                    for (row, tie) in ui.ties.iter().enumerate().skip(first).take(room) {
                        let text = format!(
                            "{} {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>13} {:>13}",
                            if row == ui.selected { ">" } else { " " },
                            format!("@{}", tie.peer),
                            tie.symbol,
                            tie.shown_to_you,
                            tie.shown_by_you,
                            tie.you_extend,
                            tie.they_extend,
                            tie.can_flow_to_you,
                            tie.can_flow_to_them,
                        );
                        let y = LIST_TOP + (row - first) as u16;
                        if y < area.height {
                            term::hit(Rect::new(area.x, area.y + y, area.width, 1), format!("row:{row}"));
                        }
                        lines.push(if row == ui.selected { Line::styled(text, bold) } else { Line::from(text) });
                    }
                    if ui.ties.is_empty() && ui.loaded {
                        lines.push(Line::from(format!("  {NO_PEOPLE}")));
                    }
                    if ui.more_ties.is_some() {
                        lines.push(Line::styled("  There are more: m reads on.", dim));
                    }
                }
                Mode::One(row) => match ui.ties.get(row) {
                    Some(tie) => {
                        let (peer, symbol) = (&tie.peer, &tie.symbol);
                        let figure = |name: String, amount: &str, about: &str| Line::from(format!("  {name:<30} {:>14} {symbol}   {about}", amount));
                        lines.push(Line::styled(format!("@{peer} · {symbol}"), head));
                        lines.push(Line::from(""));
                        lines.push(Line::styled(format!("  {}", standing(tie)), bold));
                        lines.push(Line::from(""));
                        lines.push(figure("Favors they have shown you".into(), &tie.shown_to_you, ""));
                        lines.push(figure("Favors you have shown them".into(), &tie.shown_by_you, ""));
                        lines.push(figure("Good will you extend".into(), &tie.you_extend, "yours to set: e"));
                        lines.push(figure("Good will they extend".into(), &tie.they_extend, "theirs to set"));
                        lines.push(figure("Can flow to you".into(), &tie.can_flow_to_you, "how much more favor they can show you"));
                        lines.push(figure(format!("Can flow back to @{peer}"), &tie.can_flow_to_them, "how much favor you can show them"));
                        lines.push(Line::from(""));
                        let passes = |on: bool| if on { "yes" } else { "no" };
                        lines.push(Line::styled(
                            format!("  Favors between others may go by way of you toward @{peer}: {}; you keep {} millionths of each.", passes(tie.your_forwarding), tie.your_fee_ppm),
                            dim,
                        ));
                        lines.push(Line::styled(format!("  By way of @{peer} toward you: {}; they keep {} millionths.", passes(tie.their_forwarding), tie.their_fee_ppm), dim));
                        lines.push(Line::styled(format!("  {BALANCE}"), dim));
                    }
                    None => lines.push(Line::styled("  There is no such tie any more.", Style::new().fg(Color::LightRed))),
                },
                Mode::History => {
                    list = true;
                    lines.push(Line::styled("History", head));
                    lines.push(Line::styled("  What was recorded for you, the newest first.", dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {:<6} {:<21} {}", "No.", "When", "What"), dim));
                    for entry in ui.entries.iter().skip(ui.scroll.min(ui.entries.len().saturating_sub(1))).take(room) {
                        let note = if entry.memo.is_empty() || entry.kind.starts_with("INVITE_") { String::new() } else { format!("  “{}”", entry.memo) };
                        lines.push(Line::from(format!("  {:<6} {:<21} {}{note}", entry.id, when(entry.time), told(entry))));
                    }
                    if ui.entries.is_empty() && ui.loaded {
                        lines.push(Line::from("  Nothing was recorded yet."));
                    }
                    if ui.more_entries.is_some() {
                        lines.push(Line::styled("  There are older ones: m reads on.", dim));
                    }
                }
                Mode::Requests => {
                    list = true;
                    let now = ui.settings.as_ref().map_or(0, |settings| settings.server_time);
                    lines.push(Line::styled("Requests", head));
                    lines.push(Line::styled("  Whoever holds a request's secret may record one favor you showed them.", dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {:<14} {:<9} {:<16} {:<16} {}", "Request", "State", "Amount", "For", "Good until"), dim));
                    let first = (ui.chosen_request + 1).saturating_sub(room);
                    for (row, request) in ui.requests.iter().enumerate().skip(first).take(room) {
                        let text = format!(
                            "{} {:<14} {:<9} {:<16} {:<16} {}",
                            if row == ui.chosen_request { ">" } else { " " },
                            &request.hash[..request.hash.len().min(12)],
                            state_of(request, now),
                            if request.amount == "0" { format!("any {}", request.symbol) } else { format!("{} {}", request.amount, request.symbol) },
                            if request.from.is_empty() { "anybody".to_string() } else { format!("@{}", request.from) },
                            when(request.expires_at),
                        );
                        lines.push(if row == ui.chosen_request { Line::styled(text, bold) } else { Line::from(text) });
                    }
                    if ui.requests.is_empty() && ui.loaded {
                        lines.push(Line::from("  No requests yet. n makes one."));
                    }
                    if ui.more_requests.is_some() {
                        lines.push(Line::styled("  There are more: m reads on.", dim));
                    }
                    let secret = match (&ui.made, ui.requests.get(ui.chosen_request)) {
                        (Some(made), Some(request)) if made.hash == request.hash => made.secret.clone(),
                        (Some(made), None) => made.secret.clone(),
                        (_, Some(request)) => request.secret.clone(),
                        _ => String::new(),
                    };
                    if !secret.is_empty() {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Its secret, for the person it is for:", dim));
                        lines.push(Line::styled(format!("  {secret}"), bold));
                    }
                }
                Mode::Settings => {
                    lines.push(Line::styled("Settings", head));
                    lines.push(Line::from(""));
                    match &ui.settings {
                        Some(settings) => {
                            lines.push(Line::from(format!(
                                "  Requests only     {}",
                                if settings.request_only { "on: a favor you showed somebody is recorded only against a request of yours" } else { "off: anybody who has a way to you can record a favor you showed them" }
                            )));
                            lines.push(Line::from(format!(
                                "  Recording favors  {}",
                                if settings.routing_ready { "ready" } else { "not set up on this network yet: ties, favors returned and requests work" }
                            )));
                            lines.push(Line::from(format!("  The chain's time   {}", when(settings.server_time))));
                        }
                        None => lines.push(Line::styled("  Not known yet: r reads again.", dim)),
                    }
                }
                Mode::Form(form) => {
                    lines.push(Line::styled(form.title(), head));
                    lines.push(Line::from(""));
                    let width = form.labels().iter().map(|label| label.chars().count()).max().unwrap_or(0) + 3;
                    for (n, label) in form.labels().iter().enumerate() {
                        let value = ui.fields.get(n).cloned().unwrap_or_default();
                        lines.push(Line::from(format!("  {label:<width$}{value}")));
                        if 2 + (n as u16) < area.height {
                            term::hit(Rect::new(area.x, area.y + 2 + n as u16, area.width, 1), format!("field:{n}"));
                        }
                        if n == ui.focus {
                            cursor = Some(((2 + width + value.chars().count()) as u16, 2 + n as u16));
                        }
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {}", form.about()), dim));
                }
                Mode::Quoted => {
                    lines.push(Line::styled("Record this favor?", head));
                    lines.push(Line::from(""));
                    if let Some((quote, memo)) = &ui.quote {
                        lines.push(Line::from(format!("  @{} showed you a favor of {} {}.", quote.payee, quote.amount, quote.symbol)));
                        if quote.fee == "0" {
                            lines.push(Line::from("  It is recorded directly between the two of you."));
                        } else {
                            lines.push(Line::from(format!("  It goes by way of others, who keep {} {}: {} {} is put on your side.", quote.fee, quote.symbol, quote.total, quote.symbol)));
                        }
                        if !memo.is_empty() {
                            lines.push(Line::from(format!("  Note: “{memo}”")));
                        }
                        lines.push(Line::styled(format!("  Good until {}. y records it.", when(quote.expires_at)), dim));
                    }
                }
            }
            if list {
                let rows = (lines.len() as u16 + 1).min(area.height);
                frame.render_widget(Paragraph::new(lines), Rect::new(area.x, area.y, area.width, rows));
                frame.render_widget(Paragraph::new(said).wrap(Wrap { trim: false }), Rect::new(area.x, area.y + rows, area.width, area.height - rows));
            } else {
                lines.push(Line::from(""));
                lines.push(said);
                frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
            }
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x.min(area.width.saturating_sub(1)), area.y + y));
                }
            }
        });
        ui.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|ui| match result {
        Ok(text) => {
            ui.message = text;
            ui.failed = false;
        }
        Err(error) => {
            ui.message = error.text().to_string();
            ui.failed = true;
        }
    });
    redraw();
}

fn refuse(words: impl Into<String>) {
    say(Err(pcp::Error::new(words.into())));
}

// ------------------------------------------------------------- the plugin

fn rest(info: &pcp::PageInfo) -> Option<String> {
    info.has_next_page.then(|| info.end_cursor.clone())
}

/// The first page of the people, and the settings. A failure is said (and
/// returned): what was read before stays, under the sentence.
async fn load() -> Result<()> {
    let people = plugin().people(Page::first(PAGE)).await;
    let settings = match &people {
        Ok(_) => plugin().settings().await,
        Err(error) => Err(error.clone()),
    };
    let result = match (people, settings) {
        (Ok(people), Ok(settings)) => with(|ui| {
            // The chosen person stays chosen where they are still there.
            let chosen = ui
                .ties
                .get(ui.selected)
                .map(|tie| (tie.peer.clone(), tie.symbol.clone()));
            ui.more_ties = rest(&people.page_info);
            ui.ties = people.edges.into_iter().map(|edge| edge.node).collect();
            let found = chosen.and_then(|(peer, symbol)| {
                ui.ties
                    .iter()
                    .position(|tie| tie.peer == peer && tie.symbol == symbol)
            });
            if let (Mode::One(_), Some(row)) = (ui.mode, found) {
                ui.mode = Mode::One(row);
            }
            ui.selected = found.unwrap_or(0);
            (ui.settings, ui.loaded) = (Some(settings), true);
            Ok(())
        }),
        (Err(error), _) | (_, Err(error)) => Err(error),
    };
    if let Err(error) = &result {
        say(Err(error.clone()));
    }
    result
}

async fn load_history(more: bool) {
    let page = match with(|ui| ui.more_entries.clone()).filter(|_| more) {
        Some(cursor) => Page::after(PAGE, cursor),
        None => Page::first(PAGE),
    };
    match plugin().history(page).await {
        Ok(read) => with(|ui| {
            if !more {
                ui.entries.clear();
            }
            // The first of what was just read is shown at the top.
            ui.scroll = ui.entries.len();
            ui.more_entries = rest(&read.page_info);
            ui.entries
                .extend(read.edges.into_iter().map(|edge| edge.node));
            ui.loaded = true;
        }),
        Err(error) => say(Err(error)),
    }
}

async fn load_requests(more: bool) {
    let page = match with(|ui| ui.more_requests.clone()).filter(|_| more) {
        Some(cursor) => Page::after(PAGE, cursor),
        None => Page::first(PAGE),
    };
    match plugin().requests(page).await {
        Ok(read) => with(|ui| {
            if !more {
                ui.requests.clear();
            }
            ui.more_requests = rest(&read.page_info);
            ui.requests
                .extend(read.edges.into_iter().map(|edge| edge.node));
            ui.chosen_request = ui.chosen_request.min(ui.requests.len().saturating_sub(1));
            ui.loaded = true;
        }),
        Err(error) => say(Err(error)),
    }
}

async fn more_people() {
    let Some(cursor) = with(|ui| ui.more_ties.clone()) else {
        return;
    };
    match plugin().people(Page::after(PAGE, cursor)).await {
        Ok(read) => with(|ui| {
            ui.more_ties = rest(&read.page_info);
            ui.ties.extend(read.edges.into_iter().map(|edge| edge.node));
        }),
        Err(error) => say(Err(error)),
    }
}

fn to(mode: Mode) {
    with(|ui| {
        ui.mode = mode;
        ui.message.clear();
        ui.failed = false;
    });
}

/// Opens a form, with what is known of the person it is about.
fn open(form: Form, back: Mode) {
    with(|ui| {
        let tie = match back {
            Mode::One(row) => ui.ties.get(row).cloned(),
            _ => None,
        };
        let symbol = tie
            .as_ref()
            .map(|tie| tie.symbol.clone())
            .unwrap_or_else(|| api::INVITE_SYMBOL.to_string());
        let peer = tie.as_ref().map(|tie| tie.peer.clone()).unwrap_or_default();
        ui.fields = match form {
            Form::Extend => match &tie {
                Some(tie) => vec![
                    peer,
                    symbol,
                    tie.you_extend.clone(),
                    tie.your_fee_ppm.to_string(),
                    if tie.your_forwarding { "y" } else { "n" }.to_string(),
                ],
                None => vec![
                    peer,
                    symbol,
                    String::new(),
                    "0".to_string(),
                    "y".to_string(),
                ],
            },
            Form::Favor => vec![peer, symbol, String::new(), String::new(), String::new()],
            Form::Return => vec![peer, symbol, String::new()],
            Form::Request => vec![symbol, "0".to_string(), "7".to_string(), String::new()],
        };
        // The first field that is still to be typed.
        ui.focus = ui.fields.iter().position(String::is_empty).unwrap_or(0);
        ui.mode = Mode::Form(form);
        ui.message.clear();
        ui.failed = false;
    });
}

/// After a command: what is shown is read again, and its sentence said.
async fn after(done: Result<api::Done>, then: Mode) {
    match done {
        Ok(done) => {
            to(then);
            if load().await.is_ok() {
                say(Ok(done.text));
            }
        }
        Err(error) => say(Err(error)),
    }
}

/// Enter on a form.
async fn submit(form: Form) {
    let fields: Vec<String> = with(|ui| {
        ui.fields
            .iter()
            .map(|field| field.trim().to_string())
            .collect()
    });
    let field = |n: usize| fields.get(n).cloned().unwrap_or_default();
    match form {
        Form::Extend => {
            let Ok(fee) = field(3).parse::<u32>() else {
                return refuse("What you keep is a whole number of millionths: 0 keeps nothing, 10000 keeps one in a hundred.");
            };
            let forwarding = match field(4).to_lowercase().as_str() {
                "y" | "yes" => true,
                "n" | "no" => false,
                _ => return refuse("Passing favors on is y or n."),
            };
            say(Ok("Waiting for your approval…".to_string()));
            after(
                command()
                    .extend(field(0), field(1), field(2), fee, forwarding)
                    .await,
                Mode::People,
            )
            .await;
        }
        Form::Favor => {
            say(Ok("Looking for a way…".to_string()));
            // No reference: the plugin makes one, and the quote carries it.
            match plugin()
                .quote(field(0), field(1), field(2), String::new(), field(4))
                .await
            {
                Ok(quote) => {
                    with(|ui| ui.quote = Some((quote, field(3))));
                    to(Mode::Quoted);
                }
                Err(error) => say(Err(error)),
            }
        }
        Form::Return => {
            say(Ok("Waiting for your approval…".to_string()));
            after(
                command()
                    .record_return(field(0), field(1), field(2), String::new())
                    .await,
                Mode::People,
            )
            .await;
        }
        Form::Request => {
            let Some(seconds) = field(2)
                .parse::<u32>()
                .ok()
                .filter(|days| (1..=30).contains(days))
                .map(|days| days * 86400)
            else {
                return refuse("A request is good for 1 to 30 days.");
            };
            say(Ok("Waiting for your approval…".to_string()));
            match command()
                .create_request(field(0), field(1), seconds, field(3))
                .await
            {
                Ok(made) => {
                    let text = made.done.text.clone();
                    let hash = made.hash.clone();
                    with(|ui| ui.made = Some(made));
                    to(Mode::Requests);
                    load_requests(false).await;
                    with(|ui| {
                        ui.chosen_request = ui
                            .requests
                            .iter()
                            .position(|request| request.hash == hash)
                            .unwrap_or(0)
                    });
                    say(Ok(text));
                }
                Err(error) => say(Err(error)),
            }
        }
    }
}

/// `y` on a quote.
async fn record() {
    let Some((quote, memo)) = with(|ui| ui.quote.clone()) else {
        return to(Mode::People);
    };
    say(Ok("Waiting for your approval…".to_string()));
    let done = command().record_favor(quote, memo).await;
    if done.is_ok() {
        with(|ui| ui.quote = None);
    }
    after(done, Mode::People).await;
}

async fn confirmed(what: Confirm) {
    say(Ok("Waiting for your approval…".to_string()));
    match what {
        // Ending it keeps what you keep and whether you pass on as they are.
        Confirm::End(peer, symbol) => {
            let kept = with(|ui| {
                ui.ties
                    .iter()
                    .find(|tie| tie.peer == peer && tie.symbol == symbol)
                    .map(|tie| (tie.your_fee_ppm, tie.your_forwarding))
            });
            let (fee, forwarding) = kept.unwrap_or((0, true));
            after(
                command()
                    .extend(peer, symbol, "0".to_string(), fee, forwarding)
                    .await,
                Mode::People,
            )
            .await;
        }
        Confirm::Revoke(hash) => match command().revoke_request(hash).await {
            Ok(done) => {
                load_requests(false).await;
                say(Ok(done.text));
            }
            Err(error) => say(Err(error)),
        },
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|ui| match &mut ui.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                ui.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            let _ = load().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // This app presents nothing for another app's request.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let (mode, busy, confirm) = with(|ui| (ui.mode, ui.busy, ui.confirm.take()));
        // One command at a time: what is typed meanwhile is not a second one.
        if busy {
            return Ok(());
        }
        with(|ui| ui.busy = true);
        let code = key.code.as_str();
        match mode {
            Mode::People | Mode::One(_) => match code {
                "y" | "Y" if confirm.is_some() => confirmed(confirm.expect("checked")).await,
                _ if confirm.is_some() => say(Ok("Nothing was changed.".to_string())),
                "e" => open(Form::Extend, mode),
                "f" => open(Form::Favor, mode),
                "t" => open(Form::Return, mode),
                "x" if mode != Mode::People => {
                    if let Mode::One(row) = mode {
                        if let Some(tie) = with(|ui| ui.ties.get(row).cloned()) {
                            with(|ui| {
                                ui.confirm =
                                    Some(Confirm::End(tie.peer.clone(), tie.symbol.clone()))
                            });
                            say(Ok(format!("End the good will you extend @{} in {}? What is on record between you stays. y: yes", tie.peer, tie.symbol)));
                        }
                    }
                }
                "Esc" | "Left" | "Backspace" if mode != Mode::People => to(Mode::People),
                "Esc" => term::client().quit(),
                "Up" if mode == Mode::People => {
                    with(|ui| ui.selected = ui.selected.saturating_sub(1))
                }
                "Down" if mode == Mode::People => {
                    with(|ui| ui.selected = (ui.selected + 1).min(ui.ties.len().saturating_sub(1)))
                }
                "Enter" if mode == Mode::People => {
                    if let Some(row) =
                        with(|ui| (ui.selected < ui.ties.len()).then_some(ui.selected))
                    {
                        to(Mode::One(row));
                    }
                }
                "h" if mode == Mode::People => {
                    to(Mode::History);
                    load_history(false).await;
                }
                "q" if mode == Mode::People => {
                    to(Mode::Requests);
                    load_requests(false).await;
                }
                "s" if mode == Mode::People => to(Mode::Settings),
                "m" if mode == Mode::People => more_people().await,
                "r" => {
                    if load().await.is_ok() {
                        say(Ok(String::new()));
                    }
                }
                // A press on a row chooses it; on the chosen row, shows it.
                row if mode == Mode::People && row.starts_with("row:") => {
                    let row = row[4..].parse::<usize>().unwrap_or(0);
                    let again = with(|ui| {
                        std::mem::replace(
                            &mut ui.selected,
                            row.min(ui.ties.len().saturating_sub(1)),
                        ) == row
                    });
                    if again && with(|ui| row < ui.ties.len()) {
                        to(Mode::One(row));
                    }
                }
                _ => {}
            },
            Mode::History => match code {
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "Up" => with(|ui| ui.scroll = ui.scroll.saturating_sub(1)),
                "Down" => {
                    with(|ui| ui.scroll = (ui.scroll + 1).min(ui.entries.len().saturating_sub(1)))
                }
                "m" => load_history(true).await,
                "r" => load_history(false).await,
                _ => {}
            },
            Mode::Requests => match code {
                "y" | "Y" if confirm.is_some() => confirmed(confirm.expect("checked")).await,
                _ if confirm.is_some() => say(Ok("Nothing was changed.".to_string())),
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "Up" => with(|ui| ui.chosen_request = ui.chosen_request.saturating_sub(1)),
                "Down" => with(|ui| {
                    ui.chosen_request =
                        (ui.chosen_request + 1).min(ui.requests.len().saturating_sub(1))
                }),
                "n" => open(Form::Request, mode),
                "m" => load_requests(true).await,
                "r" => load_requests(false).await,
                "v" => match with(|ui| ui.requests.get(ui.chosen_request).cloned()) {
                    Some(request) if !request.used && !request.revoked => {
                        with(|ui| ui.confirm = Some(Confirm::Revoke(request.hash.clone())));
                        say(Ok(format!(
                            "Revoke request {}? It cannot be used any more. y: yes",
                            &request.hash[..request.hash.len().min(12)]
                        )));
                    }
                    Some(_) => refuse("Only a request that can still be used is revoked."),
                    None => {}
                },
                _ => {}
            },
            Mode::Settings => match code {
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "o" => {
                    match with(|ui| ui.settings.as_ref().map(|settings| settings.request_only)) {
                        Some(on) => {
                            say(Ok("Waiting for your approval…".to_string()));
                            after(command().set_receiving(!on).await, Mode::Settings).await;
                        }
                        None => refuse("Not known yet: r reads again."),
                    }
                }
                "r" => {
                    if load().await.is_ok() {
                        say(Ok(String::new()));
                    }
                }
                _ => {}
            },
            Mode::Form(form) => {
                let last = form.labels().len() - 1;
                match code {
                    "Esc" => to(if form == Form::Request {
                        Mode::Requests
                    } else {
                        Mode::People
                    }),
                    "Tab" | "Down" => {
                        with(|ui| ui.focus = if ui.focus == last { 0 } else { ui.focus + 1 })
                    }
                    "BackTab" | "Up" => {
                        with(|ui| ui.focus = if ui.focus == 0 { last } else { ui.focus - 1 })
                    }
                    "Enter" => submit(form).await,
                    "Backspace" => with(|ui| {
                        let focus = ui.focus;
                        ui.fields[focus].pop();
                    }),
                    field if field.starts_with("field:") => {
                        with(|ui| ui.focus = field[6..].parse::<usize>().unwrap_or(0).min(last))
                    }
                    c if c.chars().count() == 1 && !key.ctrl => with(|ui| {
                        let focus = ui.focus;
                        ui.fields[focus].push_str(c);
                    }),
                    _ => {}
                }
            }
            Mode::Quoted => match code {
                "y" | "Y" => record().await,
                "Esc" | "Left" | "Backspace" => to(Mode::Form(Form::Favor)),
                _ => {}
            },
        }
        with(|ui| ui.busy = false);
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        // What can be pointed at is declared while drawing: a press there arrives as a key.
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        // The client's messages only: what the plugin says changed was
        // changed by a command made here, after which this view reads again.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_said_as_a_day_in_utc() {
        assert_eq!(when(0), "1970-01-01 00:00 UTC");
        assert_eq!(when(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(when(1_797_516_300), "2026-12-17 14:05 UTC");
    }

    #[test]
    fn what_stands_between_two_people_is_said_in_favor_words() {
        let mut tie = api::Tie {
            peer: "bob".into(),
            symbol: "PSI".into(),
            shown_to_you: "200".into(),
            shown_by_you: "0".into(),
            ..Default::default()
        };
        assert_eq!(
            standing(&tie),
            "Favor @bob showed you: 200 PSI. Return the favor when you can."
        );
        (tie.shown_to_you, tie.shown_by_you) = ("0".into(), "3.5".into());
        assert_eq!(
            standing(&tie),
            "Favors you have shown @bob: 3.5 PSI. @bob can return the favor."
        );
        tie.shown_by_you = "0".into();
        assert_eq!(standing(&tie), "You and @bob are even in PSI.");
    }
}
