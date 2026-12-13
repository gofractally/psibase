//! Key notes on a terminal: the `/cli/cli.wasm` of `notes-x` and of
//! `notes-y` (one module; the app is the one it was opened as).
//!
//! One screen, the same as the page's: the user's key in this app, a note
//! to seal to somebody's key in this app, and the notes sealed to the
//! user here, opened. It asks its own app's plugin and nothing else. The
//! plugin asks the host to use the user's key in the app (`app_decap`):
//! in a terminal that is clpsi's vault process, which has the account's
//! key roots where the terminal was signed in through the browser. Where
//! it has none, or they are locked, the screen says so in the host's own
//! sentence; it never shows that as "no notes".

use key_notes_plugin_core as core_;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

core_::api!("notes");

/// The directory's states of an account's roots (`key_roots_client_api::state`).
const ROOTS: u8 = 1;
const NO_ROOTS: u8 = 2;

#[derive(Default)]
pub struct Notes {
    screen: Option<Screen>,
    /// Who the note is for, and the note.
    pub fields: [String; 2],
    pub focus: usize,
    /// The user's keys in this app, as the directory gives them.
    pub mine: Option<Mine>,
    /// Why they could not be read.
    pub mine_failed: Option<String>,
    pub inbox: Vec<Read>,
    /// Why the notes could not be read or opened: the host's sentence.
    pub inbox_failed: Option<String>,
    pub message: String,
    pub failed: bool,
}

thread_local! {
    static NOTES: RefCell<Notes> = RefCell::new(Notes::default());
}

fn with<R>(f: impl FnOnce(&mut Notes) -> R) -> R {
    NOTES.with(|n| f(&mut n.borrow_mut()))
}

fn plugin() -> api::Proxy<Remote> {
    api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "Tab: to / note   Enter: seal and send   Ctrl-R: read again   Esc: leave";

/// How a line is to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Head,
    Plain,
    Dim,
    Good,
    Bad,
}

fn short(key: &[u8]) -> String {
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    match hex.len() > 20 {
        true => format!("{}…{}", &hex[..10], &hex[hex.len() - 8..]),
        false => hex,
    }
}

/// The screen as lines: all of what is shown, for the drawing and for tests.
pub fn lines(n: &Notes, app: &str) -> Vec<(String, Tone)> {
    let mut lines = vec![
        (format!("Key notes: {app}"), Tone::Head),
        (String::new(), Tone::Plain),
    ];
    match (&n.mine, &n.mine_failed) {
        (_, Some(why)) => lines.push((
            format!("  Your key in this app could not be read: {why}"),
            Tone::Bad,
        )),
        (None, None) => lines.push(("  Reading your key in this app…".to_string(), Tone::Dim)),
        (Some(mine), None) if mine.state == ROOTS => {
            // (`key`: the key this app publishes for the user, as their vault says it. `sig`: the older root's, which signs.)
            lines.push((
                format!(
                    "  Your key in {app}: sealed to {}   signs {}",
                    short(&mine.key),
                    short(&mine.sig)
                ),
                Tone::Plain,
            ));
            lines.push((
                "  It is yours in this app only: in another app the same account has another key."
                    .to_string(),
                Tone::Dim,
            ));
        }
        (Some(mine), None) if mine.state == NO_ROOTS => {
            // (The vault here did not say the user's key in this app. What is PUBLISHED for the account is another
            // matter, and is not what this line is about.)
            lines.push(("  This terminal's vault did not say your key in this app: what is sealed to you here cannot be opened. Sign in through the browser again.".to_string(), Tone::Bad))
        }
        (Some(_), None) => lines.push((
            "  The network does not know your account.".to_string(),
            Tone::Bad,
        )),
    }
    lines.push((String::new(), Tone::Plain));
    lines.push((format!("  To      {}", n.fields[0]), Tone::Plain));
    lines.push((format!("  Note    {}", n.fields[1]), Tone::Plain));
    let keeps = n.mine.as_ref().map_or(true, |mine| mine.keeps);
    lines.push((
        match keeps {
            true => "  Enter seals the note to their key in this app and sends it. They need never have opened the app.".to_string(),
            false => "  This app keeps no notes: Enter seals the note to their key in this app and says how long the sealed note is.".to_string(),
        },
        Tone::Dim,
    ));
    lines.push((
        format!("  {}", n.message),
        if n.failed { Tone::Bad } else { Tone::Good },
    ));
    lines.push((String::new(), Tone::Plain));
    if !keeps {
        return lines;
    }
    match &n.inbox_failed {
        // Not "none": the notes are not known, or could not be opened.
        Some(why) => lines.push((
            format!("  The notes sealed to you could not be opened: {why}"),
            Tone::Bad,
        )),
        None if n.inbox.is_empty() => {
            lines.push(("  No notes are sealed to you here.".to_string(), Tone::Dim))
        }
        None => {
            lines.push((
                "  Sealed to you here, the newest first:".to_string(),
                Tone::Plain,
            ));
            for note in &n.inbox {
                match note.opened {
                    true => lines.push((
                        format!("  {:>3}  {}: {}", note.n, note.from, note.text),
                        Tone::Plain,
                    )),
                    false => lines.push((
                        format!(
                            "  {:>3}  {}: (not opened: {})",
                            note.n, note.from, note.problem
                        ),
                        Tone::Bad,
                    )),
                }
            }
        }
    }
    lines
}

fn redraw() {
    let app = host::service();
    with(|n| {
        let Some(mut screen) = n.screen.take() else {
            return;
        };
        let shown = lines(n, &app);
        // The row of each field, for the cursor: they follow the key's lines.
        let to_row = shown
            .iter()
            .position(|(line, _)| line.starts_with("  To      "))
            .unwrap_or(0) as u16;
        screen.draw(|frame| {
            let area = frame.area();
            let styled: Vec<Line> = shown
                .iter()
                .map(|(text, tone)| {
                    Line::styled(
                        text.clone(),
                        match tone {
                            Tone::Head => Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                            Tone::Plain => Style::new(),
                            Tone::Dim => Style::new().fg(Color::DarkGray),
                            Tone::Good => Style::new().fg(Color::Green),
                            Tone::Bad => Style::new().fg(Color::LightRed),
                        },
                    )
                })
                .collect();
            frame.render_widget(Paragraph::new(styled).wrap(Wrap { trim: false }), area);
            let x = 10 + n.fields[n.focus].chars().count() as u16;
            if area.height > to_row + n.focus as u16 && x < area.width {
                frame.set_cursor_position((area.x + x, area.y + to_row + n.focus as u16));
            }
        });
        n.screen = Some(screen);
    });
}

async fn load() {
    match plugin().mine().await {
        Ok(mine) => with(|n| (n.mine, n.mine_failed) = (Some(mine), None)),
        Err(error) => with(|n| (n.mine, n.mine_failed) = (None, Some(error.text().to_string()))),
    }
    redraw();
    if with(|n| {
        n.mine
            .as_ref()
            .is_some_and(|mine| mine.keeps && mine.state == ROOTS)
    }) {
        match plugin().inbox().await {
            Ok(mut inbox) => with(|n| {
                inbox.sort_by(|a, b| b.n.cmp(&a.n));
                (n.inbox, n.inbox_failed) = (inbox, None);
            }),
            // The host's sentence (the vault is locked here; this terminal was not given the roots): shown as it is.
            Err(error) => {
                with(|n| (n.inbox, n.inbox_failed) = (Vec::new(), Some(error.text().to_string())))
            }
        }
    }
    redraw();
}

fn say(text: impl Into<String>, failed: bool) {
    with(|n| (n.message, n.failed) = (text.into(), failed));
    redraw();
}

async fn send() {
    let (to, note, keeps) = with(|n| {
        (
            n.fields[0].trim().to_string(),
            n.fields[1].clone(),
            n.mine.as_ref().map_or(true, |mine| mine.keeps),
        )
    });
    if to.is_empty() || note.is_empty() {
        return say("To: an account's name. Note: what to seal for them.", true);
    }
    say("Sealing…", false);
    let done = match keeps {
        true => plugin().send(to.clone(), note).await,
        false => plugin().seal_for(to.clone(), note).await,
    };
    match done {
        Ok(sealed) if sealed.state == ROOTS => {
            with(|n| n.fields[1].clear());
            say(
                match keeps {
                    true => format!("Sealed to {to}'s key in this app and sent ({} bytes). Only {to} opens it, and only in this app.", sealed.sealed.len()),
                    false => format!("Sealed to {to}'s key in this app: {} bytes. Only {to} opens it, and only in this app.", sealed.sealed.len()),
                },
                false,
            );
        }
        // No roots: said as that. Nothing was sealed, to anything.
        Ok(sealed) if sealed.state == NO_ROOTS => say(
            format!("{to} has published no key roots: nothing was sealed and nothing was sent."),
            true,
        ),
        Ok(_) => say(
            format!("There is no account {to}: nothing was sealed."),
            true,
        ),
        Err(error) => say(error.text().to_string(), true),
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|n| match &mut n.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                n.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            load().await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "Tab" | "Down" | "Up" | "BackTab" => with(|n| n.focus = 1 - n.focus),
            "Enter" if with(|n| n.focus) == 0 => with(|n| n.focus = 1),
            "Enter" => send().await,
            "r" if key.ctrl => load().await,
            "Backspace" => with(|n| {
                let focus = n.focus;
                n.fields[focus].pop();
            }),
            c if c.chars().count() == 1 && !key.ctrl => with(|n| {
                let focus = n.focus;
                n.fields[focus].push_str(c);
            }),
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
        // The client's messages only: the notes' plugin emits no events.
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

    fn text(n: &Notes) -> String {
        lines(n, "notes-x")
            .into_iter()
            .map(|(line, _)| line)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn mine(state: u8, keeps: bool) -> Mine {
        Mine {
            app: "notes-x".into(),
            state,
            enc: vec![2; 33],
            sig: vec![3; 33],
            keeps,
            key: vec![4; 33],
            published: 1,
        }
    }

    #[test]
    fn the_screen_shows_the_users_key_in_the_app_and_the_notes_opened() {
        let mut n = Notes {
            mine: Some(mine(ROOTS, true)),
            ..Notes::default()
        };
        n.inbox = vec![
            Read {
                n: 2,
                from: "carol".into(),
                opened: false,
                problem: "not sealed to your key in this app".into(),
                ..Read::default()
            },
            Read {
                n: 1,
                from: "alice".into(),
                opened: true,
                text: "for bob only".into(),
                ..Read::default()
            },
        ];
        let shown = text(&n);
        assert!(
            shown.contains(
                "Your key in notes-x: sealed to 0404040404…04040404   signs 0303030303…03030303"
            ),
            "{shown}"
        );
        assert!(shown.contains("    1  alice: for bob only"));
        assert!(shown.contains("    2  carol: (not opened: not sealed to your key in this app)"));
        // A note that did not open is said in its own tone, not passed over.
        assert!(lines(&n, "notes-x")
            .iter()
            .any(|(line, tone)| line.contains("carol") && *tone == Tone::Bad));
    }

    #[test]
    fn a_vault_that_cannot_use_the_key_is_said_in_the_hosts_sentence_and_never_as_no_notes() {
        let mut n = Notes {
            mine: Some(mine(ROOTS, true)),
            ..Notes::default()
        };
        assert!(text(&n).contains("No notes are sealed to you here."));
        n.inbox_failed = Some(
            "the key of bob is locked in this terminal's vault: unlock it with its passphrase"
                .into(),
        );
        let shown = text(&n);
        assert!(
            shown
                .contains("could not be opened: the key of bob is locked in this terminal's vault")
                && !shown.contains("No notes"),
            "{shown}"
        );
        // The vault did not say the user's key in the app: said as that, and never as "you have published nothing".
        let none = Notes {
            mine: Some(mine(NO_ROOTS, true)),
            ..Notes::default()
        };
        assert!(
            text(&none).contains("This terminal's vault did not say your key in this app")
                && !text(&none).contains("published")
        );
        let failed = Notes {
            mine_failed: Some("sign in first".into()),
            ..Notes::default()
        };
        assert!(text(&failed).contains("could not be read: sign in first"));
    }

    #[test]
    fn an_app_that_keeps_no_notes_shows_no_inbox_and_says_what_enter_does() {
        let n = Notes {
            mine: Some(mine(ROOTS, false)),
            ..Notes::default()
        };
        let shown = text(&n);
        assert!(
            shown.contains("This app keeps no notes")
                && !shown.contains("Sealed to you here")
                && !shown.contains("No notes are sealed"),
            "{shown}"
        );
    }
}
