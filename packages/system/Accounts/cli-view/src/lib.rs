//! Accounts on a terminal: `accounts`'s `/cli/cli.wasm`.
//!
//! The same view as accounts' page (packages/system/Accounts/ui), in the
//! same steps and words: the tabs it can answer today (Profile, Services;
//! `model::TABS` says why), replacing the account's program from a
//! file the person chooses in the terminal's own chooser, the requests of
//! other apps to replace it, and the apps always trusted to; and the same
//! about the account's pages (the requests to publish them or to take them
//! down, the apps always trusted to publish them). What is shown
//! and what each key does is `model` (no terminal in it; tests/screen.rs).
//! Here: the drawing, and accounts' client plugin behind the model.
//!
//! WHAT IT SHOWS OF THE PERSON'S DECISIONS it reads through FOUR LIVE QUERIES
//! on its own app's plugin (`queries`), kept open for as long as the view
//! is: each is answered again when what it selects changes, and the view
//! draws the answer. It reads nothing again itself, and takes no event to
//! read by. The same flow as the page (ui/src/plugin-live.ts).

pub mod model;
pub mod queries;

use accounts_client_api as api;
use model::{Ask, Heard, Model};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

thread_local! {
    static MODEL: RefCell<Model> = RefCell::new(Model::default());
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
    /// The live queries, for as long as the view is open.
    static WATCHES: RefCell<Vec<live::Watch>> = const { RefCell::new(Vec::new()) };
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

/// Opens the view's live queries: every answer is put into the model and
/// drawn. Kept until the view ends.
fn watch() {
    let app = host::service();
    let requests = queries::requests::Variables {}
        .request()
        .expect("a query without parameters");
    let trusted = queries::trusted::Variables {}
        .request()
        .expect("a query without parameters");
    let page_requests = queries::page_requests::Variables {}
        .request()
        .expect("a query without parameters");
    let trusted_pages = queries::trusted_pages::Variables {}
        .request()
        .expect("a query without parameters");
    let watches = vec![
        live::watch(&app, requests, |item| {
            with(|m| m.requests_item(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
        live::watch(&app, trusted, |item| {
            with(|m| m.trusted_item(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
        live::watch(&app, page_requests, |item| {
            with(|m| m.page_requests_item(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
        live::watch(&app, trusted_pages, |item| {
            with(|m| m.trusted_pages_item(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
    ];
    WATCHES.with(|w| *w.borrow_mut() = watches);
}

/// Does what the model asks of the plugin, and tells the model what became
/// of it. Nothing is read here: the live queries say what changed.
///
/// NOT KNOWN TODAY: whether an account has a program is the `setcode`
/// service's to say, and accounts' plugin has no query of it. The view says
/// nothing of it (`Model::program` stays unknown) until there is one.
async fn run(asks: Vec<Ask>) {
    let words = |error: pcp::Error| error.text().to_string();
    for ask in asks {
        let heard = match ask {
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
            Ask::AnswerRequest { id, allow, always } => Heard::Answered(
                plugin()
                    .answer_request(id, allow, always)
                    .await
                    .map_err(words),
            ),
            Ask::Distrust { account, app } => {
                Heard::Distrusted(plugin().distrust(account, app).await.map_err(words))
            }
            Ask::DistrustEntry { account, app, kind } => Heard::Distrusted(
                plugin()
                    .distrust_entry(account, app, kind)
                    .await
                    .map_err(words),
            ),
            Ask::Leave => {
                term::client().quit();
                continue;
            }
        };
        with(|m| m.heard(heard));
        redraw();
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
        if first {
            with(|m| m.signed_in(&host::user()));
            watch();
        }
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, request: String) -> Result<()> {
        // The client brought this view to the front for a request: what it
        // is, is in the live answer of the requests that wait.
        with(|m| m.present(&request));
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|m| m.press(key.code.as_str()));
        redraw();
        run(asks).await;
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    contract: 4,
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            // (Nobody else has anything to tell this view: it reads through its live queries.)
            Ok(Vec::new())
        }
    },
}
