//! Accounts on a terminal: `accounts`'s `/cli/cli.wasm`.
//!
//! The same view as accounts' page (packages/system/Accounts/ui), in the
//! same steps and words: the tabs it can answer today (Profile, Services;
//! `model::TABS` says why), replacing the account's program from a
//! file the person chooses in the terminal's own chooser, the requests of
//! other apps to replace it, and the apps always trusted to. What is shown
//! and what each key does is `model` (no terminal in it; tests/screen.rs).
//! Here: the drawing, and the LIVE answerer of the model's asks, which is
//! accounts' client plugin.

pub mod model;

use accounts_client_api::{self as api, events::ApiHandler as EventsHandler};
use model::{Ask, Heard, Model, ProgramState};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

thread_local! {
    static MODEL: RefCell<Model> = RefCell::new(Model::default());
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Model) -> R) -> R {
    MODEL.with(|m| f(&mut m.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

/// The key a line of the screen stands for, where pointing at it presses one.
fn key_of(line: &str) -> Option<&'static str> {
    let line = line.trim_start();
    [
        ("a   ", "a"),
        ("d   ", "d"),
        ("[", "t"),
        ("Enter   ", "Enter"),
        ("Esc     ", "Esc"),
        ("▸ Details", "i"),
        ("▾ Details", "i"),
    ]
    .into_iter()
    .find(|(start, _)| line.starts_with(start))
    .map(|(_, key)| key)
}

fn redraw() {
    let (lines, hint, failed) = with(|m| (model::lines(m), m.hint(), m.failed));
    SCREEN.with(|screen| {
        let mut screen = screen.borrow_mut();
        let Some(screen) = screen.as_mut() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let last = lines.len().saturating_sub(1);
            let message = with(|m| !m.message.is_empty());
            let styled: Vec<Line> = lines
                .iter()
                .enumerate()
                .map(|(at, line)| {
                    if let Some(key) = key_of(line).filter(|_| (at as u16) < area.height) {
                        term::hit(Rect::new(area.x, area.y + at as u16, area.width, 1), key);
                    }
                    match (at, message && at == last) {
                        (0, _) => Line::styled(line.clone(), head),
                        (_, true) => Line::styled(
                            line.clone(),
                            Style::new().fg(if failed {
                                Color::LightRed
                            } else {
                                Color::Green
                            }),
                        ),
                        _ => Line::from(line.clone()),
                    }
                })
                .collect();
            frame.render_widget(Paragraph::new(styled).wrap(Wrap { trim: false }), area);
        });
    });
    term::client().hint(hint.to_string());
}

/// THE LIVE HOOKS: one ask, answered by accounts' client plugin.
async fn answer(ask: Ask) -> Option<Heard> {
    let words = |error: pcp::Error| error.text().to_string();
    Some(match ask {
        // NOT KNOWN TODAY: whether an account has a program is the `setcode` service's to say, and accounts'
        // plugin has no read of it. The view says nothing of it until there is one.
        Ask::Program { .. } => Heard::Program(ProgramState::Unknown),
        Ask::ChooseProgram => match plugin().choose_program().await {
            Ok(chosen) => Heard::Chosen(chosen),
            Err(error) => Heard::Failed(format!("No file was chosen: {}", words(error))),
        },
        Ask::ReplaceProgram { account, chosen } => Heard::Replaced(
            plugin()
                .replace_program(account, chosen.handle, chosen.code_hash)
                .await
                .map(|_| ())
                .map_err(words),
        ),
        Ask::Requests => match plugin().requests(Page::first(100)).await {
            Ok(rows) => Heard::Requests(rows.edges.into_iter().map(|edge| edge.node).collect()),
            Err(error) => Heard::Failed(words(error)),
        },
        Ask::PendingRequest { id } => match plugin().pending_request(id).await {
            Ok(asking) => Heard::Presented(asking),
            Err(error) => Heard::Failed(words(error)),
        },
        Ask::AnswerRequest { id, allow, always } => Heard::Answered(
            plugin()
                .answer_request(id, allow, always)
                .await
                .map_err(words),
        ),
        Ask::Trusted => match plugin().trusted(Page::first(100)).await {
            Ok(rows) => Heard::Trusted(rows.edges.into_iter().map(|edge| edge.node).collect()),
            Err(error) => Heard::Failed(words(error)),
        },
        Ask::Distrust { account, app } => {
            Heard::Distrusted(plugin().distrust(account, app).await.map_err(words))
        }
        Ask::Leave => {
            term::client().quit();
            return None;
        }
    })
}

/// The asks, answered in order, and what the model asks because of each answer.
async fn run(mut asks: Vec<Ask>) {
    redraw();
    while !asks.is_empty() {
        let ask = asks.remove(0);
        if let Some(heard) = answer(ask).await {
            asks.extend(with(|m| m.heard(heard)));
            redraw();
        }
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = SCREEN.with(|screen| {
            let mut screen = screen.borrow_mut();
            match screen.as_mut() {
                Some(screen) => {
                    screen.resize(cols, rows);
                    false
                }
                None => {
                    *screen = Some(Screen::new(cols, rows));
                    true
                }
            }
        });
        match first {
            true => {
                let reads = with(|m| m.signed_in(&host::user()));
                run(reads).await
            }
            false => redraw(),
        }
        Ok(())
    }

    async fn present(&self, _route: String, request: String) -> Result<()> {
        // The client brought this view to the front for a request.
        let asks = with(|m| m.present(&request));
        run(asks).await;
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|m| m.press(key.code.as_str()));
        run(asks).await;
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

impl EventsHandler for View {
    async fn requests_changed(&self) -> Result<()> {
        run(vec![Ask::Requests]).await;
        Ok(())
    }
    async fn trust_changed(&self, _app: String) -> Result<()> {
        run(vec![Ask::Trusted]).await;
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
