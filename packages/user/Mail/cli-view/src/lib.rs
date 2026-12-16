//! Mail on a terminal: `mail`'s `/cli/cli.wasm`.
//!
//! A view of the app's own plugin, as the page is: the inbox, one letter,
//! and writing one. What is drawn ([`lines`]) and what a key does
//! ([`press`]) are plain code over a [`Model`]; the rest asks the plugin.
//! A letter's text is shown as text, as it was written.

use mail_client_api::{self as api, sent, Message};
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

/// What the screen is drawn from.
#[derive(Debug, Default, Clone)]
pub struct Model {
    pub mode: Mode,
    /// The inbox; None: not read yet.
    pub letters: Option<Vec<Message>>,
    /// Letters that are there and could not be opened.
    pub unopened: u32,
    pub chosen: usize,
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
    Load,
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
            out.extend(letter.body.lines().map(str::to_string));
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
                    let letter = &mut m.letters.as_mut().unwrap()[m.chosen];
                    if letter.unread {
                        letter.unread = false;
                        return Some(Effect::Opened(letter.id.clone()));
                    }
                }
                "c" if !key.ctrl => {
                    *m = Model {
                        mode: Mode::Write,
                        letters: m.letters.take(),
                        unopened: m.unopened,
                        chosen: m.chosen,
                        ..Model::default()
                    };
                }
                "r" if !key.ctrl => {
                    m.letters = None;
                    m.said.clear();
                    return Some(Effect::Load);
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

struct State {
    screen: Option<Screen>,
    model: Model,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { screen: None, model: Model::default() });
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

async fn load() {
    match plugin().inbox().await {
        Ok(inbox) => with(|s| {
            s.model.chosen = s.model.chosen.min(inbox.letters.len().saturating_sub(1));
            s.model.unopened = inbox.unopened;
            s.model.letters = Some(inbox.letters);
        }),
        Err(error) => with(|s| {
            s.model.letters = Some(Vec::new());
            s.model.said = format!("Your letters could not be read: {}", error.text());
        }),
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
            load().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let effect = with(|s| press(&mut s.model, &key));
        redraw();
        match effect {
            Some(Effect::Quit) => term::client().quit(),
            Some(Effect::Load) => load().await,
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
