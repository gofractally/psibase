//! ChainMail on a terminal: `mail`'s `/cli/cli.wasm`.
//!
//! A folder's list, reading a thread, writing a message and answering
//! one, searching, changing folder, and putting a label on a thread.
//!
//! It holds no logic: every key is a call to its own app's plugin (the
//! same one the page uses), and it reads again when the plugin says the
//! mail changed. [`draw`] is plain: what is shown is a function of
//! [`Screenful`], which the tests draw without a host.

use mail_client_api::{self as api, events::ApiHandler as EventsHandler};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

pub const PAGE: u32 = 50;
const HINT_LIST: &str = "Enter read   c write   / search   g folders   s star   e archive   # trash   l label   u check   q leave";
const HINT_READ: &str = "r reply   a reply to all   f forward   s star   e archive   # trash   Up/Down scroll   Esc back";
const HINT_WRITE: &str = "Tab next field   Ctrl+S send   Esc keep as a draft and close";

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Mode {
    #[default]
    List,
    /// A thread, and how far it is scrolled.
    Read { view: api::ThreadView, top: usize },
    /// A message being written: to (as typed, separated by spaces), subject, body; which is typed into.
    Write { message: api::Compose, to: String, focus: usize },
    /// Typing what to search for.
    Search(String),
    /// Choosing a folder.
    Folders(usize),
    /// Typing the label to put on the selected thread (or take off, if it has it).
    Label(String),
}

/// Everything that is shown.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Screenful {
    pub status: api::Status,
    pub folders: Vec<api::Folder>,
    pub folder: String,
    pub query: String,
    pub lines: Vec<api::ThreadLine>,
    pub selected: usize,
    pub mode: Mode,
    pub message: String,
    pub failed: bool,
}

#[derive(Default)]
struct View {
    screen: Option<Screen>,
    shown: Screenful,
}

thread_local! {
    static VIEW: RefCell<View> = RefCell::new(View { shown: Screenful { folder: api::folder::INBOX.to_string(), ..Default::default() }, ..Default::default() });
}

fn with<R>(f: impl FnOnce(&mut View) -> R) -> R {
    VIEW.with(|view| f(&mut view.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

/// A date for a list: `12 Dec 14:05` (UTC: a view has no time zone of its own).
pub fn when(ms: u64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (days, rest) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    let z = days + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{day:>2} {} {:02}:{:02}", MONTHS[(month - 1) as usize], rest / 3_600_000, rest / 60_000 % 60)
}

fn cut(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    if text.chars().count() > width && width > 1 {
        out.pop();
        out.push('…');
    }
    out
}

/// What is shown, as lines of text: the whole view.
pub fn draw(shown: &Screenful, cols: u16, rows: u16) -> Vec<Line<'static>> {
    let width = cols as usize;
    let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut out: Vec<Line> = Vec::new();
    let folder_name = shown.folders.iter().find(|f| f.id == shown.folder).map_or(shown.folder.clone(), |f| f.name.clone());
    let title = match (&shown.mode, shown.query.is_empty()) {
        (Mode::Read { view, .. }, _) => if view.subject.is_empty() { "(no subject)".to_string() } else { view.subject.clone() },
        (Mode::Write { .. }, _) => "New message".to_string(),
        (Mode::Folders(_), _) => "Folders".to_string(),
        (_, true) => folder_name,
        (_, false) => format!("Results for “{}”", shown.query),
    };
    let who = match (shown.status.user.as_str(), shown.status.open, shown.status.keys.as_str()) {
        ("", _, _) => "nobody is signed in".to_string(),
        (_, false, api::keys::OTHER_PASSKEY) => "this device's keys are not this account's: the mail cannot be opened here".to_string(),
        (_, false, _) => "your mail is being set up: press u to try again".to_string(),
        (user, true, _) => format!("{user} · {} unread", shown.status.unread),
    };
    out.push(Line::from(vec![Span::styled(format!("ChainMail  {title}"), head), Span::styled(format!("   {who}"), dim)]));
    out.push(Line::from(""));
    let body_rows = (rows as usize).saturating_sub(4);
    match &shown.mode {
        Mode::List | Mode::Search(_) | Mode::Label(_) => {
            if shown.lines.is_empty() {
                out.push(Line::from(Span::styled(if shown.query.is_empty() { "Nothing here." } else { "Nothing matches." }, dim)));
            }
            let first = shown.selected.saturating_sub(body_rows.saturating_sub(1));
            for (n, line) in shown.lines.iter().enumerate().skip(first).take(body_rows) {
                let people = if line.draft && line.count == 0 { "Draft".to_string() } else { line.people.join(", ") };
                let count = if line.count > 1 { format!(" ({})", line.count) } else { String::new() };
                let labels: String = line.labels.iter().map(|label| format!(" [{label}]")).collect();
                let marks = format!("{}{}{}", if line.starred { "★" } else { " " }, if line.attachments { "@" } else { " " }, if line.trouble { "!" } else { " " });
                let subject = if line.subject.is_empty() { "(no subject)" } else { &line.subject };
                // (A narrow terminal gives the names less, so that some of the subject is always seen.)
                let names = (width / 4).clamp(8, 18);
                let text = format!("{} {marks} {:<names$} {}{labels} - {}", if n == shown.selected { ">" } else { " " }, cut(&format!("{people}{count}"), names), subject, line.snippet);
                let date = when(line.last_ms);
                let room = width.saturating_sub(date.len() + 1);
                let mut style = if line.unread { bold } else { Style::new() };
                if n == shown.selected {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                out.push(Line::from(Span::styled(format!("{:<room$} {date}", cut(&text, room)), style)));
            }
        }
        Mode::Read { view, top } => {
            let mut text: Vec<Line> = Vec::new();
            for message in &view.messages {
                let from = if message.mine { "me".to_string() } else if message.from_name.is_empty() { message.from.clone() } else { format!("{} ({})", message.from_name, message.from) };
                let to: Vec<&str> = message.to.iter().chain(&message.cc).map(String::as_str).collect();
                text.push(Line::from(vec![Span::styled(if message.draft { "Draft".to_string() } else { from }, bold), Span::styled(format!("  to {}   {}", to.join(", "), when(message.sent_ms)), dim)]));
                if !message.note.is_empty() {
                    text.push(Line::from(Span::styled(message.note.clone(), Style::new().fg(Color::Yellow))));
                }
                // (Markdown, as the plugin says it for a place that draws no formatting.)
                for line in message.body_text.lines() {
                    text.push(Line::from(Span::styled(line.to_string(), if line.starts_with('>') { dim } else { Style::new() })));
                }
                for file in &message.attachments {
                    text.push(Line::from(Span::styled(format!("@ {} ({} bytes)", file.name, file.size), dim)));
                }
                text.push(Line::from(Span::styled("─".repeat(width.min(60)), dim)));
            }
            if view.messages.is_empty() {
                text.push(Line::from(Span::styled("This mail is gone: it passed the date its sender gave it, or it was deleted.", dim)));
            }
            out.extend(text.into_iter().skip(*top).take(body_rows));
        }
        Mode::Write { message, to, focus } => {
            let field = |n: usize, name: &str, value: &str| Line::from(vec![Span::styled(format!("{name:<9}"), if *focus == n { head } else { dim }), Span::raw(format!("{value}{}", if *focus == n { "_" } else { "" }))]);
            out.push(field(0, "To", to));
            out.push(field(1, "Subject", &message.subject));
            out.push(Line::from(""));
            let lines: Vec<&str> = message.body.split('\n').collect();
            let first = lines.len().saturating_sub(body_rows.saturating_sub(4));
            for (n, line) in lines.iter().enumerate().skip(first) {
                out.push(Line::from(format!("{line}{}", if *focus == 2 && n + 1 == lines.len() { "_" } else { "" })));
            }
        }
        Mode::Folders(at) => {
            for (n, folder) in shown.folders.iter().enumerate() {
                let count = if folder.unread > 0 { format!("  {}", folder.unread) } else { String::new() };
                let style = if n == *at { Style::new().add_modifier(Modifier::REVERSED) } else { Style::new() };
                out.push(Line::from(Span::styled(format!("{} {}{count}", if folder.label { "#" } else { " " }, folder.name), style)));
            }
        }
    }
    while out.len() + 2 < rows as usize {
        out.push(Line::from(""));
    }
    out.truncate((rows as usize).saturating_sub(2));
    out.push(match &shown.mode {
        Mode::Search(text) => Line::from(format!("Search: {text}_")),
        Mode::Label(text) => Line::from(format!("Label: {text}_")),
        _ => Line::from(Span::styled(shown.message.clone(), if shown.failed { Style::new().fg(Color::Red) } else { Style::new().fg(Color::Green) })),
    });
    out
}

fn hint(mode: &Mode) -> &'static str {
    match mode {
        Mode::Read { .. } => HINT_READ,
        Mode::Write { .. } => HINT_WRITE,
        Mode::Search(_) | Mode::Label(_) => "Enter: done   Esc: leave it",
        Mode::Folders(_) => "Enter: open   Esc: back",
        Mode::List => HINT_LIST,
    }
}

fn redraw() {
    with(|view| {
        let Some(mut screen) = view.screen.take() else { return };
        let shown = view.shown.clone();
        screen.draw(|frame| {
            let area = frame.area();
            frame.render_widget(Paragraph::new(draw(&shown, area.width, area.height)), area);
        });
        view.screen = Some(screen);
    });
    term::client().hint(with(|view| hint(&view.shown.mode)).to_string());
}

fn say(result: Result<String>) {
    with(|view| match result {
        Ok(text) => (view.shown.message, view.shown.failed) = (text, false),
        Err(error) => (view.shown.message, view.shown.failed) = (error.text().to_string(), true),
    });
}

fn enter(mode: Mode) {
    with(|view| view.shown.mode = mode);
}

/// Reads what is shown again.
async fn reload() {
    let (folder, query) = with(|view| (view.shown.folder.clone(), view.shown.query.clone()));
    let read = async {
        let status = plugin().status().await?;
        if !status.open {
            return Ok((status, Vec::new(), Vec::new()));
        }
        let folders = plugin().folders().await?;
        let lines = plugin().threads(folder, query, Page::first(PAGE)).await?;
        Ok((status, folders, lines.edges.into_iter().map(|edge| edge.node).collect()))
    };
    match read.await {
        Ok((status, folders, lines)) => with(|view| {
            view.shown.status = status;
            view.shown.folders = folders;
            view.shown.lines = lines;
            view.shown.selected = view.shown.selected.min(view.shown.lines.len().saturating_sub(1));
        }),
        Err(error) => say(Err(error)),
    }
    // A thread that is open is read again too.
    if let Mode::Read { view: open, top } = with(|view| view.shown.mode.clone()) {
        if let Ok(view) = plugin().thread(open.thread.clone()).await {
            enter(Mode::Read { view, top });
        }
    }
    redraw();
}

async fn open_mail() {
    match plugin().open().await {
        Ok(_) => say(Ok(String::new())),
        Err(error) => say(Err(error)),
    }
    reload().await;
}

fn typed(text: &mut String, key: &Key) -> bool {
    match key.code.as_str() {
        "Backspace" => {
            text.pop();
            true
        }
        "Space" => {
            text.push(' ');
            true
        }
        c if c.chars().count() == 1 && !key.ctrl => {
            text.push_str(c);
            true
        }
        _ => false,
    }
}

async fn mark(ids: Vec<String>, what: &str, done: &str) {
    say(plugin().mark(ids, what.to_string(), true).await.map(|_| done.to_string()));
    reload().await;
}

async fn write(message: Result<api::Compose>) {
    match message {
        Ok(message) => {
            let to = message.to.join(" ");
            let focus = if to.is_empty() { 0 } else { 2 };
            enter(Mode::Write { message, to, focus });
        }
        Err(error) => say(Err(error)),
    }
}

struct Handler;

impl ViewHandler for Handler {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|view| match &mut view.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                view.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            open_mail().await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        let (mode, selected) = with(|view| (view.shown.mode.clone(), view.shown.lines.get(view.shown.selected).cloned()));
        match mode {
            Mode::List => match code {
                "q" | "Esc" => term::client().quit(),
                "Up" | "k" => with(|view| view.shown.selected = view.shown.selected.saturating_sub(1)),
                "Down" | "j" => with(|view| view.shown.selected = (view.shown.selected + 1).min(view.shown.lines.len().saturating_sub(1))),
                "u" => {
                    let came = plugin().sync().await;
                    say(came.map(|n| if n == 0 { "No new mail".to_string() } else { format!("{n} new") }));
                    reload().await;
                }
                "c" => write(Ok(api::Compose::default())).await,
                "/" => enter(Mode::Search(with(|view| view.shown.query.clone()))),
                "g" => enter(Mode::Folders(with(|view| view.shown.folders.iter().position(|f| f.id == view.shown.folder).unwrap_or(0)))),
                _ => {
                    let Some(line) = selected else { return Ok(redraw()) };
                    match code {
                        "Enter" | "o" if line.draft && line.count == 0 => write(plugin().draft(line.thread).await).await,
                        "Enter" | "o" => match plugin().thread(line.thread.clone()).await {
                            Ok(view) => {
                                let unread: Vec<String> = view.messages.iter().filter(|m| !m.read && !m.mine && !m.draft).map(|m| m.id.clone()).collect();
                                enter(Mode::Read { view, top: 0 });
                                if !unread.is_empty() {
                                    let _ = plugin().mark(unread, api::mark::READ.to_string(), false).await;
                                }
                            }
                            Err(error) => say(Err(error)),
                        },
                        "s" => mark(vec![line.thread], if line.starred { api::mark::UNSTAR } else { api::mark::STAR }, "").await,
                        "e" => mark(vec![line.thread], api::mark::ARCHIVE, "Archived").await,
                        "#" => mark(vec![line.thread], api::mark::TRASH, "Moved to the trash").await,
                        "l" => enter(Mode::Label(String::new())),
                        _ => {}
                    }
                }
            },
            Mode::Read { view, top } => {
                let last = view.messages.iter().rev().find(|m| !m.draft).map(|m| m.id.clone());
                match (code, last) {
                    ("Esc" | "q" | "u", _) => {
                        enter(Mode::List);
                        reload().await;
                    }
                    ("Down" | "j", _) => enter(Mode::Read { view, top: top + 1 }),
                    ("Up" | "k", _) => enter(Mode::Read { view, top: top.saturating_sub(1) }),
                    ("r", Some(id)) => write(plugin().answer(id, "reply".to_string()).await).await,
                    ("a", Some(id)) => write(plugin().answer(id, "all".to_string()).await).await,
                    ("f", Some(id)) => write(plugin().answer(id, "forward".to_string()).await).await,
                    ("s", Some(_)) => {
                        let starred = view.messages.iter().any(|m| m.starred);
                        mark(vec![view.thread.clone()], if starred { api::mark::UNSTAR } else { api::mark::STAR }, if starred { "Star removed" } else { "Starred" }).await;
                    }
                    ("e", Some(_)) => {
                        enter(Mode::List);
                        mark(vec![view.thread.clone()], api::mark::ARCHIVE, "Archived").await;
                    }
                    ("#", Some(_)) => {
                        enter(Mode::List);
                        mark(vec![view.thread.clone()], api::mark::TRASH, "Moved to the trash").await;
                    }
                    _ => {}
                }
            }
            Mode::Write { mut message, mut to, focus } => {
                message.to = to.split([' ', ',', ';']).filter(|part| !part.is_empty()).map(str::to_string).collect();
                match code {
                    "Esc" => {
                        let nothing = message.to.is_empty() && message.subject.is_empty() && message.body.trim().is_empty();
                        if !nothing {
                            say(plugin().save_draft(message).await.map(|_| "Kept as a draft".to_string()));
                        }
                        enter(Mode::List);
                        reload().await;
                    }
                    "s" if key.ctrl => match plugin().send(message.clone()).await {
                        Ok(sent) if !sent.refused.is_empty() => {
                            let why: Vec<String> = sent
                                .refused
                                .iter()
                                .map(|r| {
                                    format!(
                                        "{} {}",
                                        r.address,
                                        match r.why.as_str() {
                                            api::person::NO_ACCOUNT => "is not an account on this network",
                                            api::person::OTHER_NETWORK => "is on another network: mail between networks is not built yet",
                                            api::person::NOT_AN_ADDRESS => "is not something mail can be sent to",
                                            _ => "cannot be written to yet",
                                        }
                                    )
                                })
                                .collect();
                            say(Err(pcp::Error::new(format!("Not sent: {}.", why.join("; ")))));
                        }
                        Ok(sent) => {
                            say(Ok(if sent.note.is_empty() { "Sent".to_string() } else { sent.note }));
                            enter(Mode::List);
                            reload().await;
                        }
                        Err(error) => say(Err(error)),
                    },
                    "Tab" => enter(Mode::Write { message, to, focus: (focus + 1) % 3 }),
                    "BackTab" => enter(Mode::Write { message, to, focus: (focus + 2) % 3 }),
                    "Enter" if focus < 2 => enter(Mode::Write { message, to, focus: focus + 1 }),
                    "Enter" => {
                        message.body.push('\n');
                        enter(Mode::Write { message, to, focus });
                    }
                    _ => {
                        let field = match focus {
                            0 => &mut to,
                            1 => &mut message.subject,
                            _ => &mut message.body,
                        };
                        typed(field, &key);
                        enter(Mode::Write { message, to, focus });
                    }
                }
            }
            Mode::Search(mut text) => match code {
                "Esc" => enter(Mode::List),
                "Enter" => {
                    with(|view| (view.shown.query, view.shown.selected, view.shown.mode) = (text.trim().to_string(), 0, Mode::List));
                    reload().await;
                }
                _ => {
                    typed(&mut text, &key);
                    enter(Mode::Search(text));
                }
            },
            Mode::Label(mut text) => match (code, selected) {
                ("Esc", _) | (_, None) => enter(Mode::List),
                ("Enter", Some(line)) => {
                    let label = text.trim().to_string();
                    let has = line.labels.contains(&label);
                    enter(Mode::List);
                    say(plugin().label(vec![line.thread], label.clone(), !has, true).await.map(|_| if has { format!("{label} taken off") } else { format!("Labelled {label}") }));
                    reload().await;
                }
                _ => {
                    typed(&mut text, &key);
                    enter(Mode::Label(text));
                }
            },
            Mode::Folders(at) => {
                let count = with(|view| view.shown.folders.len());
                match code {
                    "Esc" | "q" => enter(Mode::List),
                    "Up" | "k" => enter(Mode::Folders(at.saturating_sub(1))),
                    "Down" | "j" => enter(Mode::Folders((at + 1).min(count.saturating_sub(1)))),
                    "Enter" => {
                        with(|view| {
                            if let Some(folder) = view.shown.folders.get(at) {
                                (view.shown.folder, view.shown.query, view.shown.selected) = (folder.id.clone(), String::new(), 0);
                            }
                            view.shown.mode = Mode::List;
                        });
                        reload().await;
                    }
                    _ => {}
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

impl EventsHandler for Handler {
    async fn changed(&self, _thread: String) -> Result<()> {
        // (Not while something is being typed: what is typed is the view's own.)
        if matches!(with(|view| view.shown.mode.clone()), Mode::List | Mode::Read { .. } | Mode::Folders(_)) {
            reload().await;
        }
        Ok(())
    }
    async fn status(&self) -> Result<()> {
        if let Ok(status) = plugin().status().await {
            with(|view| view.shown.status = status);
            redraw();
        }
        Ok(())
    }
    async fn arrived(&self, from: String, subject: String, _thread: String) -> Result<()> {
        say(Ok(format!("New mail from {from}: {subject}")));
        redraw();
        Ok(())
    }
    async fn peer_send(&self, _to: String, _instance: String, _bytes: Vec<u8>) -> Result<()> {
        Ok(())
    }
    async fn rtc_offer(&self, _cid: String, _account: String, _device: String) -> Result<()> {
        Ok(())
    }
    async fn rtc_answer(&self, _cid: String, _account: String, _device: String, _sdp: String) -> Result<()> {
        Ok(())
    }
    async fn rtc_accept(&self, _cid: String, _sdp: String) -> Result<()> {
        Ok(())
    }
    async fn rtc_send(&self, _cid: String, _bytes: Vec<u8>) -> Result<()> {
        Ok(())
    }
    async fn rtc_close(&self, _cid: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&Handler, &m.method, &m.body).await
        } else {
            api::events::api_dispatch(&Handler, &m.method, &m.body).await
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|line| line.spans.iter().map(|span| span.content.as_ref()).collect::<String>()).collect()
    }

    fn line(subject: &str, from: &str, unread: bool) -> api::ThreadLine {
        api::ThreadLine { thread: "00".repeat(16), subject: subject.into(), snippet: "the beginning".into(), people: vec![from.into()], count: 1, unread, last_ms: 1_797_084_300_000, ..Default::default() }
    }

    fn shown() -> Screenful {
        Screenful {
            status: api::Status { user: "dana".into(), open: true, keys: api::keys::READY.into(), unread: 1, ..Default::default() },
            folders: vec![api::Folder { id: "inbox".into(), name: "Inbox".into(), unread: 1, total: 2, ..Default::default() }, api::Folder { id: "label:Work".into(), name: "Work".into(), label: true, ..Default::default() }],
            folder: "inbox".into(),
            lines: vec![line("Lunch on Friday", "Alice Liddell", true), api::ThreadLine { starred: true, attachments: true, labels: vec!["Work".into()], count: 3, ..line("Quarterly numbers", "bob", false) }],
            ..Default::default()
        }
    }

    #[test]
    fn the_list_says_who_what_and_when_unread_in_bold_and_never_wider_than_the_terminal() {
        for cols in [40u16, 80, 120] {
            let lines = draw(&shown(), cols, 12);
            assert_eq!(lines.len(), 11, "one row is the client's");
            let said = text(&lines);
            assert!(said[0].starts_with("ChainMail  Inbox") && said[0].contains("dana · 1 unread"));
            assert!(said[2].starts_with(">") && said[2].contains("Alice") && said[2].contains("Lunch"), "{said:?}");
            assert!(said[3].contains("★@") && said[3].contains("bob (3)"));
            assert!(cols < 80 || said[2].contains("Alice Liddell") && said[2].contains("Lunch on Friday"));
            assert!(said.iter().skip(2).all(|line| line.chars().count() <= cols as usize), "{said:?}");
            assert!(lines[2].spans[0].style.add_modifier.contains(Modifier::BOLD));
            assert!(!lines[3].spans[0].style.add_modifier.contains(Modifier::BOLD));
        }
        assert!(text(&draw(&shown(), 100, 12))[3].contains("[Work]"));
        assert!(text(&draw(&shown(), 100, 12))[2].ends_with("12 Dec 14:05"));
    }

    #[test]
    fn a_thread_a_message_being_written_the_folders_and_the_states_with_no_mail() {
        let message = api::MessageView { id: "01".repeat(16), from: "alice".into(), from_name: "Alice Liddell".into(), to: vec!["dana".into()], body: "Are you **free**?\n> earlier words".into(), body_text: "Are you free?\n> earlier words".into(), sent_ms: 1_797_084_300_000, ..Default::default() };
        let mut read = shown();
        read.mode = Mode::Read { view: api::ThreadView { thread: "00".repeat(16), subject: "Lunch on Friday".into(), messages: vec![message], ..Default::default() }, top: 0 };
        let said = text(&draw(&read, 80, 20));
        assert!(said[0].contains("Lunch on Friday") && said[2].starts_with("Alice Liddell (alice)  to dana") && said[3] == "Are you free?" && said[4] == "> earlier words");

        let mut write = shown();
        write.mode = Mode::Write { message: api::Compose { subject: "Hello".into(), body: "first\nsecond".into(), ..Default::default() }, to: "alice bob".into(), focus: 2 };
        let said = text(&draw(&write, 80, 20));
        assert!(said[2].starts_with("To") && said[2].ends_with("alice bob") && said[3].ends_with("Hello") && said[5] == "first" && said[6] == "second_");

        let mut folders = shown();
        folders.mode = Mode::Folders(1);
        assert!(text(&draw(&folders, 80, 20))[3].starts_with("# Work"));

        let mut closed = shown();
        closed.status = api::Status { user: "dana".into(), keys: api::keys::NO_ROOTS.into(), ..Default::default() };
        closed.lines.clear();
        assert!(text(&draw(&closed, 80, 20))[0].contains("being set up"));
        closed.status.keys = api::keys::OTHER_PASSKEY.into();
        assert!(text(&draw(&closed, 80, 20))[0].contains("cannot be opened here"));
        let mut search = shown();
        search.mode = Mode::Search("from:alice".into());
        assert_eq!(text(&draw(&search, 80, 20)).last().unwrap(), "Search: from:alice_");
    }
}
