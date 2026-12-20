//! Mail on a terminal: `mail`'s `/cli/cli.wasm`.
//!
//! A view of the app's own plugin, as the page is: the inbox, one letter,
//! and writing one. What is drawn ([`lines`]), what a key does ([`press`])
//! and what an answer of the plugin changes ([`took_inbox`],
//! [`took_letter`]) are plain code over a [`Model`]; the rest asks the
//! plugin. A letter's text is shown as text, as it was written.
//!
//! WHAT IS SHOWN IS WATCHED: the inbox, and the text of the letter that is
//! open, are live queries of the plugin ([`queries`]). The view keeps no
//! letters of its own and changes none: a letter opened is no longer
//! marked when the plugin's next answer says so.
//!
//! NOT LIVE. Nothing tells the plugin of a new letter: what is shown is as
//! of the plugin's last read, and the view says so with that read's time.
//! `r` has the plugin read again (`check`). Nothing here reads because
//! time passed.

pub mod queries;

use mail_client_api::{self as api, sent};
use psibase_client_plugin::live::{self, Live};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

pub const HINT_LIST: &str =
    "Up/Down: choose   Enter: open   c: compose   r: check again   Esc: leave";
pub const HINT_READ: &str = "r: reply   Esc: back";
pub const HINT_WRITE: &str = "Tab: next line   Enter on Send: send   Esc: discard";
/// The mark for what is not kept current: the time of the read shown follows it.
pub const NOT_LIVE: &str = "Not live";
/// The plugin was replaced by one with another schema while the view was open.
pub const UPDATED: &str = "Mail was updated: open it again.";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    List,
    Read,
    Write,
}

/// The lines of a letter being written: who for, the subject, the text, and Send.
pub const TO: usize = 0;
pub const SUBJECT: usize = 1;
pub const TEXT: usize = 2;
pub const SEND: usize = 3;

/// A letter as the list shows it: without its text.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub from: String,
    pub subject: String,
    pub first_line: String,
    pub time_ms: u64,
    pub unread: bool,
}

/// What the screen is drawn from.
#[derive(Debug, Default, Clone)]
pub struct Model {
    pub mode: Mode,
    /// The inbox as the plugin last said it; None: not said yet.
    pub letters: Option<Vec<Row>>,
    /// Letters that are there and could not be opened.
    pub unopened: u32,
    /// When the plugin read the inbox that is shown, by the device's clock: milliseconds since 1970.
    pub read_ms: u64,
    /// The plugin's own word: nothing keeps what it says current.
    pub not_live: bool,
    pub chosen: usize,
    /// The text of the letter that is open, with the letter's id: as the plugin last said it.
    pub text: Option<(String, String)>,
    /// The letter being written.
    pub fields: [String; 3],
    pub focus: usize,
    /// The id of the letter being answered; empty: none.
    pub in_reply_to: String,
    /// One line to the person: what happened, or what is wrong.
    pub said: String,
    pub sending: bool,
}

/// What a key asks of the plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// The plugin reads again.
    Check,
    /// The letter with this id was opened.
    Opened(String),
    Send,
    Quit,
}

/// A time as a day and a minute, UTC: "2033-05-18 03:33".
pub fn when(ms: u64) -> String {
    let seconds = ms / 1000;
    let (minute, hour) = ((seconds / 60) % 60, (seconds / 3600) % 24);
    // (Days to a civil date: the usual arithmetic on eras of 400 years.)
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{minute:02}")
}

fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let mut short: String = text.chars().take(most.saturating_sub(1)).collect();
    short.push('…');
    short
}

/// What became of a send, to the person.
pub fn sent_words(to: &str, state: u8) -> String {
    match state {
        sent::SENT => format!("Sent to {to}."),
        sent::NO_KEY => format!("{to} cannot be written to yet: they have not used their account."),
        sent::NO_ACCOUNT => format!("Nobody here is called {to}."),
        sent::KEY_CHANGED => format!(
            "{to}'s safety details changed. Look at the change in your account before you write to them."
        ),
        _ => "The letter was not sent.".to_string(),
    }
}

/// The screen, as text.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    match m.mode {
        Mode::List => {
            out.push("Mail: Inbox".to_string());
            if m.not_live {
                out.push(format!("  {NOT_LIVE}, as of {} (UTC)", when(m.read_ms)));
            }
            out.push(String::new());
            match &m.letters {
                None => out.push("  Checking…".to_string()),
                Some(letters) if letters.is_empty() => {
                    out.push("  No letters yet. Press c to write one.".to_string())
                }
                Some(letters) => out.extend(letters.iter().enumerate().map(|(at, letter)| {
                    let subject = if letter.subject.is_empty() {
                        "(no subject)"
                    } else {
                        &letter.subject
                    };
                    format!(
                        "{}{} {:<18} {}  {}  {}",
                        if at == m.chosen { ">" } else { " " },
                        if letter.unread { "*" } else { " " },
                        letter.from,
                        when(letter.time_ms),
                        cut(subject, 28),
                        cut(&letter.first_line, 24)
                    )
                })),
            }
            if m.unopened > 0 {
                out.push(String::new());
                out.push(format!("  {} could not be opened.", m.unopened));
            }
        }
        Mode::Read => {
            let Some(letter) = m.letters.as_ref().and_then(|all| all.get(m.chosen)) else {
                return vec![
                    "Mail".to_string(),
                    String::new(),
                    "  That letter is gone.".to_string(),
                ];
            };
            out.push(format!(
                "Mail: {}",
                if letter.subject.is_empty() {
                    "(no subject)"
                } else {
                    &letter.subject
                }
            ));
            out.push(format!(
                "From {}   {} (UTC)",
                letter.from,
                when(letter.time_ms)
            ));
            out.push(String::new());
            // (Its text is the plugin's answer for THIS letter; until that came there is none.)
            if let Some((_, text)) = m.text.as_ref().filter(|(id, _)| *id == letter.id) {
                out.extend(text.lines().map(str::to_string));
            }
        }
        Mode::Write => {
            out.push(
                if m.in_reply_to.is_empty() {
                    "Mail: New letter"
                } else {
                    "Mail: Reply"
                }
                .to_string(),
            );
            out.push(String::new());
            let mark = |line: usize| if m.focus == line { ">" } else { " " };
            out.push(format!("{} To:      {}", mark(TO), m.fields[TO]));
            out.push(format!("{} Subject: {}", mark(SUBJECT), m.fields[SUBJECT]));
            out.push(format!("{} Letter:", mark(TEXT)));
            out.extend(m.fields[TEXT].split('\n').map(|line| format!("    {line}")));
            out.push(String::new());
            out.push(format!(
                "{} [ {} ]",
                mark(SEND),
                if m.sending { "Sending…" } else { "Send" }
            ));
        }
    }
    if !m.said.is_empty() {
        out.push(String::new());
        out.push(format!("  {}", m.said));
    }
    out
}

pub fn hint(mode: Mode) -> &'static str {
    match mode {
        Mode::List => HINT_LIST,
        Mode::Read => HINT_READ,
        Mode::Write => HINT_WRITE,
    }
}

/// "Re: " once (as the plugin's `letters::reply_subject`, which a view cannot link).
fn reply_subject(subject: &str) -> String {
    let subject = subject.trim();
    if subject
        .get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("re:"))
    {
        subject.to_string()
    } else {
        format!("Re: {subject}")
    }
}

/// WHAT A KEY DOES to the model, and what it asks of the plugin.
pub fn press(m: &mut Model, key: &Key) -> Option<Effect> {
    let code = key.code.as_str();
    match m.mode {
        Mode::List => {
            let count = m.letters.as_ref().map_or(0, Vec::len);
            match code {
                "Esc" => return Some(Effect::Quit),
                "Up" => m.chosen = m.chosen.saturating_sub(1),
                "Down" if m.chosen + 1 < count => m.chosen += 1,
                "Enter" if m.chosen < count => {
                    m.mode = Mode::Read;
                    m.said.clear();
                    // (That it waits no longer is the plugin's next answer, not the view's to say.)
                    let letter = &m.letters.as_ref().unwrap()[m.chosen];
                    if letter.unread {
                        return Some(Effect::Opened(letter.id.clone()));
                    }
                }
                "c" if !key.ctrl => {
                    m.mode = Mode::Write;
                    m.fields = Default::default();
                    m.focus = TO;
                    m.in_reply_to.clear();
                    m.said.clear();
                }
                // THE PERSON SAYS SO: the plugin reads again. What is shown stays until it has.
                "r" if !key.ctrl => {
                    m.said.clear();
                    return Some(Effect::Check);
                }
                _ => {}
            }
        }
        Mode::Read => match code {
            "Esc" | "Left" => m.mode = Mode::List,
            "r" if !key.ctrl => {
                if let Some(letter) = m.letters.as_ref().and_then(|all| all.get(m.chosen)) {
                    m.fields = [
                        letter.from.clone(),
                        reply_subject(&letter.subject),
                        String::new(),
                    ];
                    m.in_reply_to = letter.id.clone();
                    m.focus = TEXT;
                    m.mode = Mode::Write;
                    m.said.clear();
                }
            }
            _ => {}
        },
        Mode::Write if m.sending => {}
        Mode::Write => match code {
            "Esc" => {
                m.mode = Mode::List;
                m.said.clear();
            }
            "Tab" | "Down" => m.focus = (m.focus + 1) % 4,
            "BackTab" | "Up" => m.focus = (m.focus + 3) % 4,
            "Enter" if m.focus == SEND => {
                m.sending = true;
                m.said.clear();
                return Some(Effect::Send);
            }
            "Enter" if m.focus == TEXT => m.fields[TEXT].push('\n'),
            "Enter" => m.focus += 1,
            "Backspace" if m.focus < SEND => {
                m.fields[m.focus].pop();
            }
            // WHO IT IS FOR is a name: lower case as it is typed, and nothing a name has not.
            c if m.focus == TO && c.chars().count() == 1 && !key.ctrl => {
                let c = c.to_ascii_lowercase();
                if c.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                {
                    m.fields[TO].push_str(&c);
                }
            }
            c if m.focus < SEND && c.chars().count() == 1 && !key.ctrl => {
                m.fields[m.focus].push_str(c)
            }
            _ => {}
        },
    }
    None
}

/// The id of the letter whose text the view shows now: the one that is watched.
pub fn reading(m: &Model) -> Option<String> {
    match m.mode {
        Mode::Read => m
            .letters
            .as_ref()
            .and_then(|all| all.get(m.chosen))
            .map(|letter| letter.id.clone()),
        _ => None,
    }
}

/// Reads one answer of a live query with the reader made for its query:
/// whether it is kept current and the data, or why there is none.
macro_rules! read {
    ($query:ident, $item:expr) => {
        $item.and_then(|live: Live| match queries::$query::read(&live.answer) {
            Ok(queries::$query::Answer::Data {
                data: Some(data),
                errors,
            }) => Ok((live.followed, data, errors)),
            Ok(queries::$query::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok(queries::$query::Answer::Refused(why)) => Err(why),
            Ok(queries::$query::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        })
    };
}

/// AN ANSWER OF THE INBOX'S QUERY (or why it ended): what is shown is
/// what the plugin says now. The letter that was chosen stays the chosen
/// one, wherever it is in the new list; a letter that was open and is
/// there no longer is gone. An answer that could not be said leaves what
/// was shown and says why.
pub fn took_inbox(m: &mut Model, item: std::result::Result<Live, String>) {
    let failed = match read!(inbox, item) {
        Ok((followed, data, errors)) => match data.inbox.flatten() {
            Some(inbox) => {
                let chosen = m
                    .letters
                    .as_ref()
                    .and_then(|all| all.get(m.chosen))
                    .map(|letter| letter.id.clone());
                let letters: Vec<Row> = inbox
                    .letters
                    .into_iter()
                    .map(|row| Row {
                        id: row.id,
                        from: row.from,
                        subject: row.subject,
                        first_line: row.first_line,
                        time_ms: row.time_ms,
                        unread: row.unread,
                    })
                    .collect();
                m.chosen = match chosen.and_then(|id| letters.iter().position(|l| l.id == id)) {
                    Some(at) => at,
                    // (Open and gone: no row is at the count, and the screen says the letter is gone.)
                    None if m.mode == Mode::Read => letters.len(),
                    None => m.chosen.min(letters.len().saturating_sub(1)),
                };
                m.letters = Some(letters);
                m.unopened = inbox.unopened;
                m.read_ms = inbox.read_ms;
                m.not_live = !followed;
                return;
            }
            // (A field that failed is null, and its reason is the answer's first error.)
            None => errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default(),
        },
        Err(why) => why,
    };
    m.letters.get_or_insert_with(Vec::new);
    m.said = format!("Your letters could not be read: {failed}");
}

/// AN ANSWER OF THE QUERY OF THE LETTER `id`: its text, as the plugin says
/// it. An answer without the letter changes nothing.
pub fn took_letter(m: &mut Model, id: &str, item: std::result::Result<Live, String>) {
    if let Ok((_, data, _)) = read!(letter, item) {
        if let Some(letter) = data.letter {
            m.text = Some((id.to_string(), letter.body));
        }
    }
}

struct State {
    screen: Option<Screen>,
    model: Model,
    /// The inbox's query, open for as long as the view is.
    inbox: Option<live::Watch>,
    /// The query of the letter that is open, with its id.
    letter: Option<(String, live::Watch)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { screen: None, model: Model::default(), inbox: None, letter: None });
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    // (A first letter has the person asked, once, whether Mail may keep files: no time of the view's.)
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

fn redraw() {
    with(|s| {
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let text: Vec<Line> = lines(&s.model)
            .into_iter()
            .enumerate()
            .map(|(i, line)| match i {
                0 => Line::styled(
                    line,
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                _ => Line::from(line),
            })
            .collect();
        screen.draw(|frame| {
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }),
                frame.area(),
            )
        });
        s.screen = Some(screen);
    });
    term::client().hint(hint(with(|s| s.model.mode)).to_string());
}

/// Opens the inbox's query: every answer is put where it is drawn from.
fn watch_inbox() {
    let Ok(request) = (queries::inbox::Variables {}).request() else {
        return;
    };
    let watch = live::watch(&host::service(), request, |item| {
        with(|s| took_inbox(&mut s.model, item.map_err(|e| e.text().to_string())));
        redraw();
    });
    with(|s| s.inbox = Some(watch));
}

/// THE LETTER THAT IS OPEN IS THE ONE WATCHED: another letter's query, or
/// one of a letter that was left, is let go of.
fn watch_letter() {
    let want = with(|s| reading(&s.model));
    if want == with(|s| s.letter.as_ref().map(|(id, _)| id.clone())) {
        return;
    }
    let before = with(|s| s.letter.take());
    drop(before);
    let Some(id) = want else {
        return;
    };
    let Ok(request) = (queries::letter::Variables { id: id.clone() }).request() else {
        return;
    };
    let of = id.clone();
    let watch = live::watch(&host::service(), request, move |item| {
        with(|s| took_letter(&mut s.model, &of, item.map_err(|e| e.text().to_string())));
        redraw();
    });
    with(|s| s.letter = Some((id, watch)));
}

/// The plugin reads again; what it read comes by the open queries.
async fn check() {
    if let Err(error) = plugin().check().await {
        with(|s| s.model.said = format!("Not checked: {}", error.text()));
    }
}

async fn send() {
    let (to, subject, body, in_reply_to) = with(|s| {
        let m = &s.model;
        (
            m.fields[TO].clone(),
            m.fields[SUBJECT].clone(),
            m.fields[TEXT].clone(),
            m.in_reply_to.clone(),
        )
    });
    let answer = plugin().send(to.clone(), subject, body, in_reply_to).await;
    with(|s| {
        let m = &mut s.model;
        m.sending = false;
        match answer {
            Ok(answer) if answer.state == sent::SENT => {
                m.mode = Mode::List;
                m.fields = Default::default();
                m.in_reply_to.clear();
                m.said = sent_words(&to, answer.state);
            }
            Ok(answer) => m.said = sent_words(&to, answer.state),
            Err(error) => m.said = error.text().to_string(),
        }
    });
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|s| match &mut s.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                s.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            watch_inbox();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let effect = with(|s| press(&mut s.model, &key));
        watch_letter();
        redraw();
        match effect {
            Some(Effect::Quit) => term::client().quit(),
            Some(Effect::Check) => check().await,
            // (Kept on the device only; a failure changes nothing the person sees.)
            Some(Effect::Opened(id)) => drop(plugin().mark_read(id).await),
            Some(Effect::Send) => send().await,
            None => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        // The client's messages only: the plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
