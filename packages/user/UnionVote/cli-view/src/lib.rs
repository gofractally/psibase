//! Union Vote on a terminal: union-vote's `/cli/cli.wasm`.
//!
//! The union page, read-only: the unions the signed-in account is a
//! member of, each with its members and the votes they hold, its open
//! motions with their tally by votes held and the time left, and the
//! motions that ended. It asks its own app's client plugin and nothing
//! else; every line is of the chain as of the last read (`r` reads
//! again).
//!
//! NOTHING IS SENT FROM HERE. A vote is cast on Union Vote's page in the
//! browser. The screen says so.
//!
//! WORDS: union, member, votes, motion. The plumbing's own are behind
//! `d`, Details, as on the page.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;
use union_vote_client_api::{self as api, Motion, Union};

/// Everything the screen shows.
#[derive(Default)]
pub struct Model {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// Its unions; None: not read yet.
    pub unions: Option<Vec<Union>>,
    /// Why the chain could not be read: the host's own sentence.
    pub failed: Option<String>,
    /// Whether Details are shown.
    pub details: bool,
}

pub const HINT: &str = "r: read again   d: details   Esc: leave";

fn count(n: u64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// A length of time in the words the page uses ("3 days", "5 hours 10 minutes").
pub fn length(seconds: u32) -> String {
    let (d, h, m) = (
        (seconds / 86_400) as u64,
        (seconds % 86_400 / 3_600) as u64,
        (seconds % 3_600 / 60) as u64,
    );
    match (d, h, m) {
        (0, 0, 0) => count(seconds as u64, "second"),
        (0, 0, m) => count(m, "minute"),
        (0, h, 0) => count(h, "hour"),
        (0, h, m) => format!("{} {}", count(h, "hour"), count(m, "minute")),
        (d, 0, _) => count(d, "day"),
        (d, h, _) => format!("{} {}", count(d, "day"), count(h, "hour")),
    }
}

/// A bar of `width` cells: yes votes filled from the left, no votes from
/// the right, and `|` where a motion passes.
pub fn bar(m: &Motion, width: usize) -> String {
    let cell = |votes: u64| {
        (votes as usize * width)
            .checked_div(m.total as usize)
            .unwrap_or(0)
    };
    let (yes, no) = (cell(m.yes), cell(m.no));
    let mark = cell(m.needed).min(width.saturating_sub(1));
    (0..width)
        .map(|i| {
            if i == mark && i >= yes {
                '|'
            } else if i < yes {
                '#'
            } else if i >= width - no {
                'x'
            } else {
                '.'
            }
        })
        .collect()
}

/// Where a motion stands, in the page's words.
pub fn standing(m: &Motion) -> String {
    match m.state.as_str() {
        "executed" => "Carried out".to_string(),
        "withdrawn" => "Withdrawn".to_string(),
        "expired" if m.passed => "Passed, not sent in time".to_string(),
        "expired" => "Did not pass".to_string(),
        _ if m.passed => format!("PASSED, waits to be sent ({} left)", length(m.seconds_left)),
        _ => format!("{} left to vote", length(m.seconds_left)),
    }
}

/// One motion, as lines.
pub fn motion_lines(m: &Motion, details: bool) -> Vec<String> {
    let open = m.state == "open";
    let mut out = vec![format!(
        "{} Motion {}  {}",
        if open && m.voted.is_empty() { "!" } else { " " },
        m.id,
        m.title
    )];
    out.push(format!(
        "      [{}]  yes {}  no {}  of {} votes; {} pass it",
        bar(m, 30),
        m.yes,
        m.no,
        m.total,
        m.needed
    ));
    let yours = match (m.voted.as_str(), open) {
        ("", true) => "you have not voted".to_string(),
        ("", false) => "you did not vote".to_string(),
        (word, _) => format!("you voted {word}"),
    };
    out.push(format!(
        "      {}   moved by {}   {yours}",
        standing(m),
        m.proposer
    ));
    if details {
        out.push(format!("      state {}   closes {}", m.state, m.closes));
    }
    out
}

/// One union, as lines.
pub fn union_lines(u: &Union, details: bool) -> Vec<String> {
    if !u.found {
        return vec![format!("  {} is not a union here.", u.account)];
    }
    let mut out = vec![format!(
        "{}   {}, {}; a motion passes at {}; voting stays open {}",
        u.account,
        count(u.members.len() as u64, "member"),
        count(u.total, "vote"),
        u.needed,
        length(u.period)
    )];
    if u.yours > 0 {
        out.push(format!(
            "  You hold {} here.",
            count(u.yours as u64, "vote")
        ));
    }
    out.push(String::new());
    for member in &u.members {
        out.push(format!(
            "  {:<18} {:>8} votes",
            member.account, member.votes
        ));
    }
    let (open, past): (Vec<&Motion>, Vec<&Motion>) =
        u.motions.iter().partition(|m| m.state == "open");
    out.push(String::new());
    match open.is_empty() {
        true => out.push("  No motion is open.".to_string()),
        false => out.push("  Open motions".to_string()),
    }
    for m in open {
        out.extend(motion_lines(m, details));
    }
    if !past.is_empty() {
        out.push(String::new());
        out.push("  Past motions".to_string());
        for m in past {
            out.extend(motion_lines(m, details));
        }
    }
    if details {
        out.push(String::new());
        out.push(format!(
            "  Governed with Union Vote (auth service {}); voting period {} seconds",
            api::SERVICE,
            u.period
        ));
    }
    out
}

/// The screen as lines: all of what is shown, for the drawing and for tests.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = vec![match m.user.is_empty() {
        true => "Union Vote".to_string(),
        false => format!("Union Vote: {}", m.user),
    }];
    out.push(String::new());
    if m.user.is_empty() {
        out.push(
            "  Nobody is signed in in this terminal. Sign in, and this shows your unions."
                .to_string(),
        );
        return out;
    }
    if let Some(why) = &m.failed {
        // Not "no unions": the chain was not read.
        out.push(format!("! Your unions could not be read: {why}"));
        return out;
    }
    let Some(unions) = &m.unions else {
        out.push("  Reading your unions…".to_string());
        return out;
    };
    if unions.is_empty() {
        out.push("  You are not a member of a union.".to_string());
        return out;
    }
    for union in unions {
        out.extend(union_lines(union, m.details));
        out.push(String::new());
    }
    out.push(
        "  Live data from this network. Nothing is sent from here: vote on Union Vote's page in the browser."
            .to_string(),
    );
    out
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
    api::api::Proxy(Remote::to(host::service()))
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
                _ if line.starts_with('!') => Line::styled(line, Style::new().fg(Color::Yellow)),
                _ if !line.starts_with(' ') && !line.is_empty() => {
                    Line::styled(line, Style::new().add_modifier(Modifier::BOLD))
                }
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
}

async fn load() {
    let user = host::user();
    with(|s| s.model.user = user.clone());
    if user.is_empty() {
        return;
    }
    match plugin().unions().await {
        Ok(unions) => with(|s| {
            s.model.failed = None;
            s.model.unions = Some(unions);
        }),
        Err(error) => with(|s| s.model.failed = Some(error.text().to_string())),
    }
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
            term::client().hint(HINT.to_string());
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
        match key.code.as_str() {
            "Esc" | "q" => term::client().quit(),
            "d" => with(|s| s.model.details = !s.model.details),
            "r" => load().await,
            _ => {}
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
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
