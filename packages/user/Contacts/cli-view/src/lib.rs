//! Contacts on a terminal: `contacts`'s `/cli/cli.wasm`.
//!
//! The user's list (a page at a time), adding, changing and removing a
//! contact, finding by nickname, bringing a saved list in and showing the
//! list as a text to save, and what other apps ask for: choosing the one
//! contact an app gets, and whether an app may look up names.
//!
//! It holds no logic. WHAT IT SHOWS IT WATCHES: three live queries on its
//! own app's plugin (the window of the list with the count, the requests
//! that wait, the apps that may look up names), kept open for as long as
//! the view is; each is answered again when what it selects changes, and
//! the view draws the answer. WHAT THE PERSON DOES is a call of the plugin
//! that answers nothing to draw: what became of it comes as the next
//! answer of a query. The view reads nothing again itself.

pub mod queries;

use api::live::{Asking, Contact, Granted, Status};
use contacts_client_api::{self as api, what};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, kind, live, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// How many contacts one screen asks for.
pub const PAGE: u32 = 20;

/// Under the list, only while changes made elsewhere do not arrive by
/// themselves.
pub const NOT_FOLLOWED: &str =
    "Not updating by itself right now. It refreshes when you open this view or make a change.";
/// The plugin was replaced by one with another schema while the view was open.
pub const UPDATED: &str = "Contacts was updated: open it again.";

#[derive(Clone, Default, PartialEq)]
enum Mode {
    #[default]
    List,
    /// Adding (`adding`) or changing: account, nickname, note, and which is typed into.
    Form {
        adding: bool,
        fields: [String; 3],
        focus: usize,
    },
    /// "Remove it?"
    Remove(Contact),
    /// Typing the beginning of a nickname.
    Find,
    /// Typing the path of a file to bring in; `replace`: contacts that are
    /// in the list already are changed to what the file says.
    Import { path: String, replace: bool },
    /// The list as a text, and how far it is scrolled.
    Export { text: String, top: usize },
    /// Another app asks for one contact: the user chooses it in the list.
    Pick(Asking),
    /// Another app asks to look up names: allow or decline.
    Allow(Asking),
    /// Another app suggests an account for the list: add it, or not.
    Suggest(Asking),
    /// The apps that may look up names, and which is selected.
    Apps(usize),
}

/// The account and the nickname offered of a `what::ADD` request.
fn suggested(ask: &Asking) -> (String, String) {
    let mut lines = ask.text.split('\n');
    (
        lines.next().unwrap_or_default().to_string(),
        lines.next().unwrap_or_default().to_string(),
    )
}

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    /// The window of the list as last answered: its rows, how many
    /// contacts come before it, and how many there are in all.
    rows: Vec<Contact>,
    from: u32,
    total: u32,
    /// How many contacts come before the window that is watched.
    skip: u32,
    selected: usize,
    /// The beginning of a nickname the list is narrowed to, if any.
    finding: Option<String>,
    status: Option<Status>,
    /// The requests that wait; None: not said yet.
    waiting: Option<Vec<Asking>>,
    granted: Vec<Granted>,
    /// A request the client brought this view to the front for, before
    /// the requests that wait were said.
    presenting: Option<String>,
    /// What is shown of Profiles is not kept current there.
    not_followed: bool,
    /// The live query of the list's window: another when the window is.
    list: Option<live::Watch>,
    /// The live queries of the requests and of the apps, for as long as
    /// the view is open.
    watches: Vec<live::Watch>,
    mode: Mode,
    message: String,
    /// More lines of the last answer (what an import left out).
    report: Vec<String>,
    failed: bool,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book::default());
}

fn with<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with(|b| f(&mut b.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "a add   e change   d remove   / find   i bring in a list   x show as text   p names from Profiles   g apps   Esc leave";
const FORM_HINT: &str = "Tab the next field   Enter save   Esc cancel";
const REMOVE_HINT: &str = "y remove   n keep";
const FIND_HINT: &str = "type the beginning of a nickname   Enter keep it   Esc show everybody";
const IMPORT_HINT: &str = "type the file's path   Tab keep or change contacts you already have   Enter bring it in   Esc cancel";
const EXPORT_HINT: &str = "↑↓ scroll   Esc back";
const PICK_HINT: &str = "↑↓ a contact   Enter choose   n nobody";
const ALLOW_HINT: &str = "a allow   d decline";
const SUGGEST_HINT: &str = "a add   d not now";
const APPS_HINT: &str = "↑↓ an app   x take its permission back   Esc back";

fn hint_of(mode: &Mode) -> &'static str {
    match mode {
        Mode::List => HINT,
        Mode::Form { .. } => FORM_HINT,
        Mode::Remove(_) => REMOVE_HINT,
        Mode::Find => FIND_HINT,
        Mode::Import { .. } => IMPORT_HINT,
        Mode::Export { .. } => EXPORT_HINT,
        Mode::Pick(_) => PICK_HINT,
        Mode::Allow(_) => ALLOW_HINT,
        Mode::Suggest(_) => SUGGEST_HINT,
        Mode::Apps(_) => APPS_HINT,
    }
}

fn enter(mode: Mode) {
    term::client().hint(hint_of(&mode).to_string());
    with(|b| b.mode = mode);
}

fn when(seconds: u64) -> String {
    // Days since 1970 to a date (civil-from-days).
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// At most `width` characters of `text`.
fn cut(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(width.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// The list's lines, and for each the row it stands for.
fn list_lines(b: &Book, lines: &mut Vec<Line<'static>>, hits: &mut Vec<(usize, String)>) {
    let dim = Style::new().fg(Color::DarkGray);
    if b.rows.is_empty() {
        match (&b.finding, &b.status) {
            (Some(prefix), _) => lines.push(Line::styled(
                format!("  No contact's nickname begins with “{prefix}”."),
                dim,
            )),
            (None, None) => lines.push(Line::styled("  …", dim)),
            (None, Some(_)) => {
                lines.push(Line::styled("  No contacts yet.", dim));
                lines.push(Line::styled(
                    "  a adds one: an account, and the name you call it by.",
                    dim,
                ));
                lines.push(Line::styled(
                    "  i brings in a list you saved on another device (there: Contacts, x).",
                    dim,
                ));
                lines.push(Line::styled("  Contacts you kept with the old Profiles page are not carried over: add them again here.", dim));
            }
        }
        return;
    }
    lines.push(Line::styled(
        format!(
            "  {:<22}{:<14}{:<24}{}",
            "Name", "Account", "Says of itself", "Note"
        ),
        dim,
    ));
    for (i, contact) in b.rows.iter().enumerate() {
        let mark = if i == b.selected { "▸" } else { " " };
        let style = if i == b.selected {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        let name = if contact.nickname.is_empty() {
            &contact.account
        } else {
            &contact.nickname
        };
        hits.push((lines.len(), format!("row:{i}")));
        lines.push(Line::styled(
            format!(
                "{mark} {:<22}{:<14}{:<24}{}",
                cut(name, 21),
                cut(&contact.account, 13),
                cut(&contact.display_name, 23),
                cut(&contact.note, 40)
            ),
            style,
        ));
    }
    match (b.from > 0, b.from + (b.rows.len() as u32) < b.total) {
        (false, true) => lines.push(Line::styled("  PageDown shows more.", dim)),
        (true, true) => lines.push(Line::styled(
            "  PageDown shows more, PageUp the ones before.",
            dim,
        )),
        (true, false) => lines.push(Line::styled(
            "  The last of them: PageUp shows the ones before.",
            dim,
        )),
        (false, false) => {}
    }
}

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let area = frame.area();
            let mut lines: Vec<Line<'static>> = Vec::new();
            let mut hits: Vec<(usize, String)> = Vec::new();
            let mut cursor = None;
            match &b.mode {
                Mode::Export { text, top } => {
                    lines.push(Line::styled("Your contacts as a text", head));
                    lines.push(Line::styled("  Select it, copy it, and save it where you keep such things. On another device: Contacts, i.", dim));
                    lines.push(Line::from(""));
                    lines.extend(text.lines().skip(*top).map(|line| Line::from(line.to_string())));
                }
                Mode::Suggest(ask) => {
                    let app = ask.app.clone();
                    let (account, nickname) = suggested(ask);
                    lines.push(Line::styled(format!("Add {account} to your contacts?"), head));
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!("  The app {app} suggests it{}.", if nickname.is_empty() { String::new() } else { format!(", called “{nickname}”") })));
                    lines.push(Line::from(format!("  Your contacts stay on this device. {app} is told only whether {account} is one of them now.")));
                    lines.push(Line::from("  You can change the nickname afterwards (e)."));
                    lines.push(Line::from(""));
                    hits.push((lines.len(), "a".to_string()));
                    lines.push(Line::styled("  a   Add contact", bold));
                    hits.push((lines.len(), "d".to_string()));
                    lines.push(Line::styled("  d   Not now", bold));
                }
                Mode::Allow(ask) => {
                    let app = ask.app.clone();
                    lines.push(Line::styled(format!("{app} asks to look up names in your contacts"), head));
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!("  The app {app} asks Contacts which account a name stands for: an account's name,")));
                    lines.push(Line::from(format!("  or a name you gave a contact. It asked while you were in the app {}{}.", ask.origin, if ask.text.is_empty() { String::new() } else { format!(" (about “{}”)", ask.text) })));
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!("  If you allow it, {app} can ask that from now on. It never gets your list, and never a note;")));
                    lines.push(Line::from("  but it could try one name after another. You can take this back here at any time (g)."));
                    lines.push(Line::from(format!("  If you decline, you type account names in {app} yourself.")));
                    lines.push(Line::from(""));
                    hits.push((lines.len(), "a".to_string()));
                    lines.push(Line::styled(format!("  a   Allow {app} to look up names"), bold));
                    hits.push((lines.len(), "d".to_string()));
                    lines.push(Line::styled("  d   Decline", bold));
                }
                Mode::Apps(selected) => {
                    lines.push(Line::styled("Apps that may look up names in your contacts", head));
                    if b.granted.is_empty() {
                        lines.push(Line::styled("  None. An app that wants to is asked about, once.", dim));
                    }
                    for (i, granted) in b.granted.iter().enumerate() {
                        let mark = if i == *selected { "▸" } else { " " };
                        lines.push(Line::styled(format!("{mark} {:<14} since {}", granted.app, when(granted.since)), if i == *selected { bold } else { Style::new() }));
                    }
                }
                mode => {
                    match mode {
                        Mode::Pick(ask) => {
                            lines.push(Line::styled(format!("{} asks you to choose a contact", ask.app), head));
                            lines.push(Line::styled(format!("  {} gets the account of the one you choose, and nothing else: not your list, no nickname, no note.", ask.app), dim));
                        }
                        _ => {
                            let count = match &b.status {
                                Some(status) if status.contacts == 1 => "1 contact · kept on this device only".to_string(),
                                Some(status) => format!("{} contacts · kept on this device only", status.contacts),
                                None => String::new(),
                            };
                            lines.push(Line::styled(format!("Your contacts   {count}"), head));
                            if let Some(prefix) = &b.finding {
                                lines.push(Line::styled(format!("  Nicknames beginning with: {prefix}"), dim));
                                if *mode == Mode::Find {
                                    cursor = Some((28 + prefix.chars().count() as u16, 1));
                                }
                            }
                        }
                    }
                    list_lines(b, &mut lines, &mut hits);
                    lines.push(Line::from(""));
                    match mode {
                        Mode::Form { adding, fields, focus } => {
                            lines.push(Line::styled(if *adding { "Add a contact" } else { "Change a contact" }, head));
                            let first = lines.len();
                            lines.push(Line::from(format!("  Account    {}", fields[0])));
                            lines.push(Line::from(format!("  Nickname   {}", fields[1])));
                            lines.push(Line::from(format!("  Note       {}", fields[2])));
                            cursor = Some((13 + fields[*focus].chars().count() as u16, (first + *focus) as u16));
                        }
                        Mode::Remove(contact) => {
                            let called = if contact.nickname.is_empty() { String::new() } else { format!(" ({})", contact.nickname) };
                            lines.push(Line::styled(format!("Remove {}{called} from your contacts?   y remove   n keep", contact.account), bold));
                        }
                        Mode::Import { path, replace } => {
                            lines.push(Line::styled("Bring in a list", head));
                            lines.push(Line::from(format!("  File   {path}")));
                            cursor = Some((9 + path.chars().count() as u16, lines.len() as u16 - 1));
                            lines.push(Line::styled(
                                if *replace { "  Contacts you already have: changed to what the file says (Tab: keep them)" } else { "  Contacts you already have: kept as they are (Tab: change them)" },
                                dim,
                            ));
                        }
                        Mode::List => {
                            if let Some(status) = &b.status {
                                lines.push(Line::styled(
                                    match (status.profiles_on, status.profiles_refused) {
                                        (false, _) => "  What accounts say of themselves (from Profiles) is not shown.  p shows it",
                                        (true, false) => "  What accounts say of themselves comes from Profiles.  p hides it",
                                        (true, true) => "  Profiles does not let Contacts read names: allow it in Profiles, then press p.",
                                    },
                                    dim,
                                ));
                            }
                            if b.not_followed {
                                lines.push(Line::styled(format!("  {NOT_FOLLOWED}"), dim));
                            }
                            let waiting = b.waiting.as_deref().unwrap_or_default();
                            if !waiting.is_empty() {
                                lines.push(Line::from(""));
                                lines.push(Line::styled("Waiting for you", head));
                                for ask in waiting {
                                    hits.push((lines.len(), "r".to_string()));
                                    lines.push(Line::from(match ask.what.as_str() {
                                        what::PICK => format!("  {} asks you to choose a contact   (r: choose)", ask.app),
                                        what::ADD => format!("  {} suggests {} as a contact   (r: decide)", ask.app, suggested(ask).0),
                                        _ => format!("  {} asks to look up names in your contacts   (r: decide)", ask.app),
                                    }));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            lines.push(Line::from(""));
            let colour = if b.failed { Color::LightRed } else { Color::Green };
            lines.push(Line::styled(format!("  {}", b.message), Style::new().fg(colour)));
            for line in &b.report {
                lines.push(Line::styled(format!("  {line}"), Style::new().fg(Color::Yellow)));
            }
            for (line, key) in hits {
                if (line as u16) < area.height {
                    term::hit(Rect::new(area.x, area.y + line as u16, area.width, 1), key);
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x, area.y + y));
                }
            }
        });
        b.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|b| {
        b.report.clear();
        match result {
            Ok(text) => {
                b.message = text;
                b.failed = false;
            }
            Err(error) => {
                b.message = match error.kind() {
                    kind::NOT_SIGNED_IN => "Sign in to see your contacts.".to_string(),
                    _ => error.text().to_string(),
                };
                b.failed = true;
            }
        }
    });
    redraw();
}

/// What became of adding, changing or removing: done, or the problem in
/// the plugin's words.
fn outcome(result: Result<api::Outcome>, done: String) -> bool {
    match result {
        Ok(outcome) if outcome.done() => {
            say(Ok(done));
            true
        }
        Ok(outcome) => {
            say(Err(pcp::Error::new(outcome.text)));
            false
        }
        Err(error) => {
            say(Err(error));
            false
        }
    }
}

/// What a live query could not say, as a failure to show.
fn unread(text: String) -> pcp::Error {
    if text == api::live::NOT_SIGNED_IN {
        pcp::Error::of(kind::NOT_SIGNED_IN, text)
    } else {
        pcp::Error::new(text)
    }
}

/// Reads one answer of a live query with the reader made for its query:
/// the data, or why there is none.
macro_rules! read {
    ($query:ident, $item:expr) => {
        $item
            .map_err(|e: pcp::Error| e.text().to_string())
            .and_then(
                |live: live::Live| match queries::$query::read(&live.answer) {
                    Ok(queries::$query::Answer::Data {
                        data: Some(data),
                        errors,
                    }) => Ok((live, data, errors.first().map(|e| e.message.clone()))),
                    Ok(queries::$query::Answer::Data { errors, .. }) => Err(errors
                        .first()
                        .map(|e| e.message.clone())
                        .unwrap_or_default()),
                    Ok(queries::$query::Answer::Refused(why)) => Err(why),
                    Ok(queries::$query::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
                    Err(why) => Err(why.to_string()),
                },
            )
    };
}

/// WATCHES THE WINDOW OF THE LIST that is to be shown (`skip`, and what is
/// being found): the query that was open for another window is let go of.
/// What is on the screen stays until this one's first answer.
fn watch_list() {
    let (skip, prefix) = with(|b| (b.skip, b.finding.clone()));
    let Ok(request) = (queries::list::Variables {
        skip,
        first: PAGE,
        prefix,
    })
    .request() else {
        return;
    };
    let watch = live::watch(&host::service(), request, move |item| {
        match read!(list, item) {
            Ok((live, data, failed)) => {
                with(|b| {
                    b.not_followed = !live.followed;
                    if let Some(status) = data.status {
                        b.status = Some(Status {
                            contacts: status.contacts,
                            profiles_on: status.profiles_on,
                            profiles_refused: status.profiles_refused,
                            waiting: status.waiting,
                        });
                    }
                    if let Some(page) = data.contacts {
                        b.from = skip;
                        b.total = page.total;
                        b.rows = page
                            .rows
                            .into_iter()
                            .map(|row| Contact {
                                account: row.account,
                                nickname: row.nickname,
                                note: row.note,
                                display_name: row.display_name,
                                ..Contact::default()
                            })
                            .collect();
                        b.selected = b.selected.min(b.rows.len().saturating_sub(1));
                    }
                });
                match failed {
                    Some(why) => say(Err(unread(why))),
                    None => redraw(),
                }
            }
            Err(why) => say(Err(unread(why))),
        }
    });
    with(|b| b.list = Some(watch));
}

/// Opens the view's live queries: every answer is put where it is drawn
/// from, and drawn. Kept until the view ends.
fn watch() {
    let app = host::service();
    let requests = queries::requests::Variables {}
        .request()
        .expect("a query without parameters");
    let permissions = queries::permissions::Variables {}
        .request()
        .expect("a query without parameters");
    let watches = vec![
        live::watch(&app, requests, |item| match read!(requests, item) {
            Ok((_, data, _)) => {
                let waiting: Vec<Asking> = data
                    .requests
                    .unwrap_or_default()
                    .into_iter()
                    .map(|row| Asking {
                        id: row.id,
                        app: row.app,
                        origin: row.origin,
                        what: row.what,
                        text: row.text,
                        asked_at: row.asked_at,
                    })
                    .collect();
                let presenting = with(|b| {
                    b.waiting = Some(waiting);
                    b.presenting.take()
                });
                match presenting {
                    Some(request) => presented(&request),
                    None => redraw(),
                }
            }
            Err(why) => say(Err(unread(why))),
        }),
        live::watch(&app, permissions, |item| match read!(permissions, item) {
            Ok((_, data, _)) => {
                with(|b| {
                    b.granted = data
                        .permissions
                        .unwrap_or_default()
                        .into_iter()
                        .map(|row| Granted {
                            app: row.app,
                            what: row.what,
                            since: row.since,
                        })
                        .collect();
                    if let Mode::Apps(selected) = &mut b.mode {
                        *selected = (*selected).min(b.granted.len().saturating_sub(1));
                    }
                });
                redraw();
            }
            Err(why) => say(Err(unread(why))),
        }),
    ];
    with(|b| b.watches = watches);
    watch_list();
}

/// Another window of the list: `skip` contacts come before it.
fn turn(skip: u32) {
    with(|b| {
        b.skip = skip;
        b.selected = 0;
    });
    watch_list();
}

/// The client brought this view to the front for `request`: what it is,
/// is in what the live query of the requests said.
fn presented(request: &str) {
    match with(|b| {
        b.waiting
            .as_ref()
            .map(|waiting| waiting.iter().find(|ask| ask.id == request).cloned())
    }) {
        Some(Some(asking)) => decide(asking),
        Some(None) => say(Ok("That request was decided already.".to_string())),
        // (Not said yet: decided when it is.)
        None => with(|b| b.presenting = Some(request.to_string())),
    }
    redraw();
}

/// The user decides a request of another app here.
fn decide(asking: Asking) {
    let moved = with(|b| {
        b.message.clear();
        b.report.clear();
        b.failed = false;
        b.selected = 0;
        b.finding.take().is_some() || std::mem::take(&mut b.skip) != 0
    });
    // (A contact is chosen from the whole list, from its top.)
    if moved {
        watch_list();
    }
    enter(match asking.what.as_str() {
        what::PICK => Mode::Pick(asking),
        what::ADD => Mode::Suggest(asking),
        _ => Mode::Allow(asking),
    });
}

/// A key typed into a line of text. False: it was not one for the text.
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

fn imported(result: api::Imported) -> (String, Vec<String>) {
    if !result.problem.is_empty() {
        return (result.text, Vec::new());
    }
    let mut said = vec![format!("{} added", result.added)];
    if result.changed > 0 {
        said.push(format!("{} changed", result.changed));
    }
    if result.kept > 0 {
        said.push(format!("{} you already had", result.kept));
    }
    if !result.skipped.is_empty() {
        said.push(format!("{} left out", result.skipped.len()));
    }
    (
        said.join(", "),
        result
            .skipped
            .into_iter()
            .take(8)
            .map(|s| format!("{}: {}", s.account, s.text))
            .collect(),
    )
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|b| match &mut b.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                b.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            watch();
        }
        Ok(())
    }

    async fn present(&self, _route: String, request: String) -> Result<()> {
        presented(&request);
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        let mode = with(|b| b.mode.clone());
        // What moves in the list, wherever a list is shown.
        if matches!(mode, Mode::List | Mode::Pick(_)) {
            match code {
                "Up" | "k" => with(|b| b.selected = b.selected.saturating_sub(1)),
                "Down" | "j" => {
                    with(|b| b.selected = (b.selected + 1).min(b.rows.len().saturating_sub(1)))
                }
                "PageDown" => {
                    if let Some(next) = with(|b| {
                        let next = b.from + b.rows.len() as u32;
                        (next < b.total).then_some(next)
                    }) {
                        turn(next);
                    }
                }
                "PageUp" => {
                    if let Some(from) = with(|b| (b.from > 0).then_some(b.from)) {
                        turn(from.saturating_sub(PAGE));
                    }
                }
                row if row.starts_with("row:") => {
                    if let Ok(row) = row[4..].parse::<usize>() {
                        with(|b| b.selected = row.min(b.rows.len().saturating_sub(1)));
                    }
                }
                _ => {}
            }
        }
        let selected = with(|b| b.rows.get(b.selected).cloned());
        match mode {
            Mode::List => match code {
                "Esc" | "q" => {
                    if with(|b| b.finding.take().is_some()) {
                        turn(0);
                    } else {
                        term::client().quit();
                    }
                }
                "a" => enter(Mode::Form {
                    adding: true,
                    fields: Default::default(),
                    focus: 0,
                }),
                "e" | "Enter" => {
                    if let Some(contact) = selected {
                        enter(Mode::Form {
                            adding: false,
                            fields: [contact.account, contact.nickname, contact.note],
                            focus: 1,
                        });
                    }
                }
                "d" => {
                    if let Some(contact) = selected {
                        enter(Mode::Remove(contact));
                    }
                }
                "/" => {
                    with(|b| b.finding = Some(String::new()));
                    enter(Mode::Find);
                    turn(0);
                }
                "i" => enter(Mode::Import {
                    path: String::new(),
                    replace: false,
                }),
                "x" => match plugin().export_list().await {
                    Ok(text) => {
                        say(Ok(String::new()));
                        enter(Mode::Export { text, top: 0 });
                    }
                    Err(error) => say(Err(error)),
                },
                "p" => {
                    let on = with(|b| {
                        b.status
                            .as_ref()
                            .is_some_and(|s| s.profiles_on && !s.profiles_refused)
                    });
                    // (Whether they are shown is the list's own answer; here
                    // only what could not be done is said.)
                    match plugin().show_profiles(!on).await {
                        Ok(()) => say(Ok(String::new())),
                        Err(error) if error.kind() == kind::NEEDS_USER => {
                            say(Err(pcp::Error::new("Profiles has to let Contacts read names first: open Profiles and allow it there, then press p here.")))
                        }
                        Err(error) => say(Err(error)),
                    }
                }
                "g" => enter(Mode::Apps(0)),
                "r" => {
                    if let Some(asking) =
                        with(|b| b.waiting.as_ref().and_then(|w| w.first().cloned()))
                    {
                        decide(asking);
                    }
                }
                _ => {}
            },
            Mode::Form {
                adding,
                mut fields,
                mut focus,
            } => match code {
                "Esc" => enter(Mode::List),
                "Tab" | "Down" => {
                    focus = if focus == 2 {
                        if adding {
                            0
                        } else {
                            1
                        }
                    } else {
                        focus + 1
                    };
                    with(|b| {
                        b.mode = Mode::Form {
                            adding,
                            fields,
                            focus,
                        }
                    });
                }
                "BackTab" | "Up" => {
                    focus = if focus == if adding { 0 } else { 1 } {
                        2
                    } else {
                        focus - 1
                    };
                    with(|b| {
                        b.mode = Mode::Form {
                            adding,
                            fields,
                            focus,
                        }
                    });
                }
                "Enter" => {
                    let [account, nickname, note] = fields.clone();
                    let result = match adding {
                        true => plugin().add(account.clone(), nickname, note).await,
                        false => plugin().edit(account.clone(), nickname, note).await,
                    };
                    if outcome(
                        result,
                        if adding {
                            format!("{} is in your contacts.", account.trim())
                        } else {
                            format!("{} is changed.", account.trim())
                        },
                    ) {
                        enter(Mode::List);
                    }
                }
                _ => {
                    if typed(&mut fields[focus], &key) {
                        with(|b| {
                            b.mode = Mode::Form {
                                adding,
                                fields,
                                focus,
                            }
                        });
                    }
                }
            },
            Mode::Remove(contact) => match code {
                "y" => {
                    enter(Mode::List);
                    outcome(
                        plugin().remove(contact.account.clone()).await,
                        format!("{} is removed from your contacts.", contact.account),
                    );
                }
                "n" | "Esc" => enter(Mode::List),
                _ => {}
            },
            Mode::Find => match code {
                "Esc" => {
                    with(|b| b.finding = None);
                    enter(Mode::List);
                    turn(0);
                }
                "Enter" => enter(Mode::List),
                _ => {
                    let mut prefix = with(|b| b.finding.clone().unwrap_or_default());
                    if typed(&mut prefix, &key) {
                        with(|b| b.finding = Some(prefix));
                        turn(0);
                    }
                }
            },
            Mode::Import { mut path, replace } => match code {
                "Esc" => enter(Mode::List),
                "Tab" => with(|b| {
                    b.mode = Mode::Import {
                        path,
                        replace: !replace,
                    }
                }),
                "Enter" => {
                    enter(Mode::List);
                    // A view has no file system: the client reads the file the user named.
                    let text = match term::ask_client().file(path.trim().to_string()).await {
                        Ok(bytes) => String::from_utf8(bytes)
                            .map_err(|_| pcp::Error::new("That file is not a text.")),
                        Err(error) => Err(error),
                    };
                    match text {
                        Ok(text) => match plugin().import_list(text, replace).await {
                            Ok(result) => {
                                let failed = !result.problem.is_empty();
                                let (message, report) = imported(result);
                                with(|b| {
                                    b.message = message;
                                    b.failed = failed;
                                    b.report = report;
                                });
                            }
                            Err(error) => say(Err(error)),
                        },
                        Err(error) => say(Err(error)),
                    }
                }
                _ => {
                    if typed(&mut path, &key) {
                        with(|b| b.mode = Mode::Import { path, replace });
                    }
                }
            },
            Mode::Export { text, top } => match code {
                "Esc" | "q" => enter(Mode::List),
                "Up" | "k" => with(|b| {
                    b.mode = Mode::Export {
                        text,
                        top: top.saturating_sub(1),
                    }
                }),
                "Down" | "j" => {
                    let top = (top + 1).min(text.lines().count().saturating_sub(1));
                    with(|b| b.mode = Mode::Export { text, top });
                }
                _ => {}
            },
            Mode::Pick(asking) => {
                let choice = match code {
                    "Enter" => selected.map(|contact| contact.account),
                    "n" | "Esc" => Some(String::new()),
                    _ => None,
                };
                if let Some(account) = choice {
                    enter(Mode::List);
                    let result = plugin().choose(asking.id.clone(), account.clone()).await;
                    say(result.map(|_| match account.is_empty() {
                        true => format!("{} gets no contact.", asking.app),
                        false => format!("{} gets {account}.", asking.app),
                    }));
                }
            }
            Mode::Suggest(asking) => {
                let add = match code {
                    "a" => Some(true),
                    "d" | "Esc" => Some(false),
                    _ => None,
                };
                if let Some(add) = add {
                    let (account, nickname) = suggested(&asking);
                    match plugin()
                        .answer_suggestion(asking.id.clone(), add, nickname)
                        .await
                    {
                        // (A nickname that cannot be: said in the plugin's words, and the request waits.)
                        Ok(outcome) if !outcome.done() => say(Err(pcp::Error::new(outcome.text))),
                        result => {
                            enter(Mode::List);
                            say(result.map(|_| {
                                if add {
                                    format!("{account} is one of your contacts.")
                                } else {
                                    format!("{account} was not added.")
                                }
                            }));
                        }
                    }
                }
            }
            Mode::Allow(asking) => {
                let allow = match code {
                    "a" => Some(true),
                    "d" | "Esc" => Some(false),
                    _ => None,
                };
                if let Some(allow) = allow {
                    enter(Mode::List);
                    let result = plugin().answer_request(asking.id.clone(), allow).await;
                    say(result.map(|_| match allow {
                        true => format!("{} may look up names in your contacts.", asking.app),
                        false => format!("{} may not look up names in your contacts.", asking.app),
                    }));
                }
            }
            Mode::Apps(selected) => match code {
                "Esc" | "q" => enter(Mode::List),
                "Up" | "k" => with(|b| b.mode = Mode::Apps(selected.saturating_sub(1))),
                "Down" | "j" => with(|b| {
                    b.mode = Mode::Apps((selected + 1).min(b.granted.len().saturating_sub(1)))
                }),
                "x" => {
                    if let Some(app) = with(|b| b.granted.get(selected).map(|g| g.app.clone())) {
                        let result = plugin().revoke(app.clone()).await;
                        say(result.map(|_| format!("{app} may no longer look up names: it is asked about again next time.")));
                        with(|b| b.mode = Mode::Apps(0));
                    }
                }
                _ => {}
            },
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            // (The plugin's event for the dock: this view reads through its live queries.)
            Ok(Vec::new())
        }
    },
}
