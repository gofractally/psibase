//! TEAMS ON A TERMINAL: the app as a text screen (`clpsi <app>`).
//!
//! A view is only a view. This file and the page (../../site/js/app.js) are
//! two faces of one app: both ask the same client plugin the same things
//! (`teams`, `team`, `lines`, `send`, …) and neither holds a key, reads a
//! file or opens a connection.
//!
//! What is here: the person's teams, a team's channels and direct
//! conversations, the lines of the one that is open, writing a line, making
//! a team and joining one. What is NOT here and is on the page only: opening
//! a thread, reactions, editing, pictures (a line says that it has some),
//! making a channel and inviting.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line as Row, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use teams_client_api::{
    self as api, events::ApiHandler as EventsHandler, Line, NewMessage, Team, TeamRef,
};

/// What the line being typed is for.
#[derive(Clone, Copy, PartialEq)]
enum Typing {
    Message,
    NewTeam,
    Join,
}

/// Everything the screen shows: copies of the plugin's last answers.
#[derive(Default)]
struct Shown {
    screen: Option<Screen>,
    /// `None` until the first answer has come.
    teams: Option<Vec<TeamRef>>,
    team_at: usize,
    team: Option<Team>,
    /// Which conversation of the team: its channels first, then the direct ones.
    at: usize,
    lines: Vec<Line>,
    typing: Option<(Typing, String)>,
    message: String,
    failed: bool,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::new(Shown::default());
    static READ: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Shown) -> R) -> R {
    SHOWN.with(|shown| f(&mut shown.borrow_mut()))
}

/// This view's own app's plugin: the view does not know its account's name.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str =
    "Enter write   ↑↓ conversation   t next team   n new team   J join   r read again   Esc leave";
const NO_TEAM_HINT: &str = "n new team   J join a team   Esc leave";
const TYPING_HINT: &str = "Enter done   Esc cancel";

/// How wide the list of conversations is.
const SIDE: u16 = 22;

/// The conversations of a team as (what the plugin calls it, what is drawn).
fn conversations(team: &Team) -> Vec<(String, String)> {
    let name = |account: &String| {
        team.people
            .iter()
            .find(|p| &p.account == account)
            .map_or(account.clone(), |p| p.name.clone())
    };
    team.channels
        .iter()
        .map(|c| (c.id.clone(), format!("# {}", c.name)))
        .chain(team.direct.iter().map(|a| (format!("@{a}"), name(a))))
        .collect()
}

fn hint() -> &'static str {
    with(|shown| match (&shown.typing, &shown.team) {
        (Some(_), _) => TYPING_HINT,
        (None, None) => NO_TEAM_HINT,
        (None, Some(_)) => HINT,
    })
}

/// A line of the conversation as rows of text no wider than `width`.
fn rows_of(line: &Line, team: &Team, width: usize) -> Vec<Row<'static>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    let name = team
        .people
        .iter()
        .find(|p| p.account == line.author)
        .map_or(line.author.clone(), |p| p.name.clone());
    // No message: somebody set how long this conversation keeps its messages.
    if let Some(days) = line.history_days {
        let kept = match days {
            0 => "forever".to_string(),
            1 => "1 day".to_string(),
            365 => "1 year".to_string(),
            days => format!("{days} days"),
        };
        return vec![Row::from(Span::styled(
            format!("— {name} set history to {kept} —"),
            dim,
        ))];
    }
    let mut head = vec![Span::styled(name, bold)];
    if !line.parent.is_empty() {
        head.push(Span::styled("  replied in a thread", dim));
    }
    if line.edited {
        head.push(Span::styled("  (edited)", dim));
    }
    let mut rows = vec![Row::from(head)];
    for part in line.text.split('\n') {
        let mut row = String::new();
        for word in part.split(' ') {
            if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > width {
                rows.push(Row::from(format!("  {row}")));
                row = String::new();
            }
            if !row.is_empty() {
                row.push(' ');
            }
            row.push_str(word);
        }
        rows.push(Row::from(format!("  {row}")));
    }
    for picture in &line.pictures {
        rows.push(Row::styled(format!("  [picture: {}]", picture.name), dim));
    }
    let mut foot = Vec::new();
    for reaction in &line.reactions {
        foot.push(format!("{} {}", reaction.emoji, reaction.by.len()));
    }
    if line.thread_count > 0 {
        foot.push(if line.thread_count == 1 {
            "1 reply".to_string()
        } else {
            format!("{} replies", line.thread_count)
        });
    }
    if !foot.is_empty() {
        rows.push(Row::styled(format!("  {}", foot.join("   ")), dim));
    }
    rows
}

fn redraw() {
    with(|shown| {
        let Some(mut screen) = shown.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let below = area.height.saturating_sub(2);

            // The bottom two rows: what is being typed, or what was last said.
            let foot = match &shown.typing {
                Some((kind, text)) => {
                    let label = match kind {
                        Typing::Message => "Message: ",
                        Typing::NewTeam => "Name of the new team: ",
                        Typing::Join => "Who invited you (their account): ",
                    };
                    if area.height > 0 {
                        frame.set_cursor_position((
                            area.x + (label.chars().count() + text.chars().count()) as u16,
                            area.y + area.height - 1,
                        ));
                    }
                    Row::from(format!("{label}{text}"))
                }
                None => Row::styled(
                    shown.message.clone(),
                    Style::new().fg(if shown.failed {
                        Color::LightRed
                    } else {
                        Color::Green
                    }),
                ),
            };
            frame.render_widget(
                Paragraph::new(foot),
                Rect::new(
                    area.x,
                    area.y + area.height.saturating_sub(1),
                    area.width,
                    area.height.min(1),
                ),
            );

            let (Some(teams), team) = (&shown.teams, &shown.team) else {
                frame.render_widget(
                    Paragraph::new(vec![
                        Row::styled("Teams", head),
                        Row::from(""),
                        Row::styled("  …", dim),
                    ]),
                    Rect::new(area.x, area.y, area.width, below),
                );
                return;
            };
            let Some(team) = team else {
                let rows = vec![
                    Row::styled("Teams", head),
                    Row::from(""),
                    Row::from(if teams.is_empty() {
                        "  You are in no team yet."
                    } else {
                        "  That team could not be read."
                    }),
                    Row::styled(
                        "  Press n to make one, or J to join one you were invited to.",
                        dim,
                    ),
                ];
                frame.render_widget(
                    Paragraph::new(rows),
                    Rect::new(area.x, area.y, area.width, below),
                );
                return;
            };

            // Left: the team and its conversations.
            let side = SIDE.min(area.width);
            let list = conversations(team);
            let mut left = vec![Row::styled(team.name.clone(), head)];
            if teams.len() > 1 {
                left.push(Row::styled(
                    format!(
                        "team {} of {}",
                        shown.team_at.min(teams.len() - 1) + 1,
                        teams.len()
                    ),
                    dim,
                ));
            }
            left.push(Row::from(""));
            for (row, (_, label)) in list.iter().enumerate() {
                if row == team.channels.len() {
                    left.push(Row::from(""));
                }
                if (left.len() as u16) < below {
                    term::hit(
                        Rect::new(area.x, area.y + left.len() as u16, side, 1),
                        format!("row:{row}"),
                    );
                }
                left.push(if row == shown.at {
                    Row::styled(format!("▸ {label}"), bold)
                } else {
                    Row::from(format!("  {label}"))
                });
            }
            frame.render_widget(Paragraph::new(left), Rect::new(area.x, area.y, side, below));

            // Right: the open conversation, its newest lines at the bottom.
            let right = Rect::new(area.x + side, area.y, area.width - side, below);
            if right.width < 4 || right.height < 2 {
                return;
            }
            let title = list
                .get(shown.at)
                .map_or(String::new(), |(_, label)| label.clone());
            let mut rows: Vec<Row> = Vec::new();
            for line in &shown.lines {
                rows.extend(rows_of(line, team, right.width as usize - 2));
            }
            if rows.is_empty() {
                rows.push(Row::styled(
                    "  Nothing here yet. Press Enter to write.",
                    dim,
                ));
            }
            let room = right.height as usize - 1;
            let skip = rows.len().saturating_sub(room);
            let mut all = vec![Row::styled(title, head)];
            all.extend(rows.into_iter().skip(skip));
            frame.render_widget(Paragraph::new(all), right);
            if !team.unread_from.is_empty() && shown.typing.is_none() && shown.message.is_empty() {
                frame.render_widget(
                    Paragraph::new(Row::styled(
                        format!(
                            "What {} wrote could not be read just now.",
                            team.unread_from.join(", ")
                        ),
                        dim,
                    )),
                    Rect::new(
                        area.x,
                        area.y + area.height.saturating_sub(1),
                        area.width,
                        area.height.min(1),
                    ),
                );
            }
        });
        shown.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|shown| match result {
        Ok(text) => {
            shown.message = text;
            shown.failed = false;
        }
        Err(error) => {
            shown.message = error.text().to_string();
            shown.failed = true;
        }
    });
    redraw();
}

/// Reads what is shown again. `again`: ask the plugin to read every member's
/// files first (one read at a time; the newest answer wins).
async fn reload(again: bool) {
    let watcher = READ.with(Watcher::clone);
    let read = watcher
        .run(|| async move {
            let teams = plugin().teams().await?;
            let at = with(|shown| shown.team_at.min(teams.len().saturating_sub(1)));
            let Some(id) = teams.get(at).map(|team| team.id.clone()) else {
                with(|shown| {
                    shown.teams = Some(teams);
                    shown.team = None;
                    shown.lines.clear();
                });
                return Ok(());
            };
            if again {
                plugin().refresh(id.clone()).await?;
            }
            // (The terminal shows the lists once, after its reads: the names are read first. Where the person said
            // no to Profiles, teammates are shown by their accounts.)
            let _ = plugin().names(id.clone()).await;
            let team = plugin().team(id.clone()).await?;
            let mut lines = Vec::new();
            let mut conversation = 0;
            if let Some(team) = &team {
                let list = conversations(team);
                conversation = with(|shown| shown.at.min(list.len().saturating_sub(1)));
                if let Some((name, _)) = list.get(conversation) {
                    lines = plugin().lines(id.clone(), name.clone()).await?;
                    // (The person is looking at these lines: they are read. The plugin keeps how far.)
                    if let Some(newest) = lines.last() {
                        let _ = plugin()
                            .mark_read(id, name.clone(), newest.id.clone())
                            .await;
                    }
                }
            }
            with(|shown| {
                shown.teams = Some(teams);
                shown.team_at = at;
                shown.team = team;
                shown.at = conversation;
                shown.lines = lines;
            });
            Ok(())
        })
        .await;
    if let Err(error) = read {
        say(Err(error));
    }
    term::client().hint(hint().to_string());
    redraw();
}

/// The team and the conversation that are open, as the plugin calls them.
fn open() -> Option<(String, String)> {
    with(|shown| {
        let team = shown.team.as_ref()?;
        Some((
            team.id.clone(),
            conversations(team).get(shown.at)?.0.clone(),
        ))
    })
}

/// Does what the typed line was for.
async fn entered(kind: Typing, text: String) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    match kind {
        Typing::Message => {
            let Some((team, conversation)) = open() else {
                return;
            };
            say(Ok("Sending…".to_string()));
            let mentions = with(|shown| {
                let people = shown
                    .team
                    .as_ref()
                    .map(|t| t.people.clone())
                    .unwrap_or_default();
                people
                    .into_iter()
                    .map(|p| p.account)
                    .filter(|a| {
                        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '@'))
                            .any(|w| w.strip_prefix('@') == Some(a.as_str()))
                    })
                    .collect()
            });
            say(plugin()
                .send(
                    team,
                    conversation,
                    NewMessage {
                        text,
                        mentions,
                        ..Default::default()
                    },
                )
                .await
                .map(|_| String::new()));
        }
        Typing::NewTeam => {
            say(Ok("Making the team…".to_string()));
            let made = plugin().create_team(text.clone()).await;
            if made.is_ok() {
                with(|shown| {
                    // The newest team is the last of the list.
                    shown.team_at = shown.teams.as_ref().map_or(0, Vec::len);
                    shown.at = 0;
                });
            }
            say(made.map(|_| format!("{text} is made.")));
        }
        Typing::Join => {
            say(Ok("Joining…".to_string()));
            let joined = plugin().join(api::typed::done(&text).to_string()).await;
            if joined.is_ok() {
                with(|shown| {
                    // The newest team is the last of the list.
                    shown.team_at = shown.teams.as_ref().map_or(0, Vec::len);
                    shown.at = 0;
                });
            }
            say(joined.map(|_| "You joined.".to_string()));
        }
    }
    reload(false).await;
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|shown| match &mut shown.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                shown.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            reload(true).await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();

        if let Some((kind, _)) = with(|shown| shown.typing.clone()) {
            match code {
                "Esc" => with(|shown| shown.typing = None),
                "Enter" => {
                    let text = with(|shown| shown.typing.take())
                        .map(|(_, text)| text)
                        .unwrap_or_default();
                    term::client().hint(hint().to_string());
                    entered(kind, text).await;
                    return Ok(());
                }
                "Backspace" => with(|shown| {
                    if let Some((_, text)) = &mut shown.typing {
                        text.pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|shown| {
                    if let Some((kind, text)) = &mut shown.typing {
                        text.push_str(c);
                        // An account's name is shown in its form as it is typed: nobody is asked to fix it.
                        if *kind == Typing::Join {
                            *text = api::typed::account_name(text);
                        }
                    }
                }),
                _ => {}
            }
            term::client().hint(hint().to_string());
            redraw();
            return Ok(());
        }

        let type_for = |kind: Typing| {
            with(|shown| {
                shown.typing = Some((kind, String::new()));
                shown.message.clear();
            })
        };
        let count = with(|shown| {
            shown
                .team
                .as_ref()
                .map_or(0, |team| conversations(team).len())
        });
        match code {
            // Esc at the top level leaves the view: the way back is never taken away.
            "Esc" | "q" => term::client().quit(),
            "Enter" | "i" if open().is_some() => type_for(Typing::Message),
            "n" => type_for(Typing::NewTeam),
            "J" => type_for(Typing::Join),
            "r" => {
                reload(true).await;
                return Ok(());
            }
            "t" => {
                with(|shown| {
                    let teams = shown.teams.as_ref().map_or(0, Vec::len);
                    if teams > 0 {
                        shown.team_at = (shown.team_at + 1) % teams;
                        shown.at = 0;
                    }
                });
                reload(true).await;
                return Ok(());
            }
            "Up" | "k" if count > 0 => {
                with(|shown| shown.at = shown.at.saturating_sub(1));
                reload(false).await;
                return Ok(());
            }
            "Down" | "j" if count > 0 => {
                with(|shown| shown.at = (shown.at + 1).min(count - 1));
                reload(false).await;
                return Ok(());
            }
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    with(|shown| shown.at = row);
                    reload(false).await;
                    return Ok(());
                }
            }
            _ => {}
        }
        term::client().hint(hint().to_string());
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

/// What the plugin tells its views.
impl EventsHandler for View {
    async fn changed(&self, team: String) -> Result<()> {
        if with(|shown| shown.team.as_ref().is_some_and(|open| open.id == team)) {
            reload(false).await;
        }
        Ok(())
    }

    async fn teams_changed(&self) -> Result<()> {
        reload(false).await;
        Ok(())
    }

    /// A live note for teammates: a terminal has no introducer to send it by. They read it when they look next.
    async fn tell(&self, _to: Vec<String>, _bytes: Vec<u8>) -> Result<()> {
        Ok(())
    }

    /// What waits for the person in the app, for its icon: a terminal view draws none.
    async fn badge_changed(&self, _badge: pcp::badge::Badge) -> Result<()> {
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
