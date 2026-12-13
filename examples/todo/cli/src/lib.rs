//! THE TERMINAL VIEW: the app as a text screen.
//!
//! What it is. A wasm file served from the app's site. The terminal client
//! (`clpsi <app>`) loads it, gives it keys, and shows the frames it draws.
//!
//! Why it exists. To show that a view is ONLY a view. This file and the
//! page (../../site/src/todo.ts) are two faces of one app. Neither knows
//! the chain exists: both ask the same client plugin the same things
//! (`items`, `add`, `done`, `remove`).
//!
//! What would go wrong if it did more. A view that sent its own
//! transactions or queries would have to be trusted with them, and every
//! new kind of client would need the app's rules written again. A view has
//! nothing to reach the network with: its only way out is a message to its
//! own app's plugin or to the screen.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use todo_client_api::{self as api, events::ApiHandler as EventsHandler, Item};

/// How many items one read asks for.
const ROWS: u32 = 100;

/// Everything the screen shows. A view keeps what it DRAWS, nothing else:
/// the list here is a copy of the plugin's last answer.
#[derive(Default)]
struct Shown {
    screen: Option<Screen>,
    /// `None` until the first answer has come.
    items: Option<Vec<Item>>,
    more: bool,
    selected: usize,
    /// The text being typed for a new item, while one is being added.
    typing: Option<String>,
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

/// This view's own app's plugin. `host::service()` is the app the view was
/// loaded for: the view does not know its account's name either.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "a add   Space done   x remove   ↑↓ move   Esc leave";
const TYPING_HINT: &str = "Enter add it   Esc cancel";

fn redraw() {
    with(|shown| {
        let Some(mut screen) = shown.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let mut lines = vec![Line::styled("To do", head), Line::from("")];
            // Lines a pointer can press, and the key each stands for.
            let mut hits: Vec<(usize, String)> = Vec::new();

            match &shown.items {
                None => lines.push(Line::styled("  …", dim)),
                Some(items) if items.is_empty() => lines.push(Line::styled(
                    "  Nothing to do. Press a to add something.",
                    dim,
                )),
                Some(items) => {
                    for (row, item) in items.iter().enumerate() {
                        let mark = if row == shown.selected { "▸" } else { " " };
                        let tick = if item.done { "x" } else { " " };
                        let mut style = if item.done { dim } else { Style::new() };
                        if row == shown.selected {
                            style = style.add_modifier(Modifier::BOLD);
                        }
                        hits.push((lines.len(), format!("row:{row}")));
                        lines.push(Line::styled(
                            format!("{mark} [{tick}] {}", item.text),
                            style,
                        ));
                    }
                    if shown.more {
                        lines.push(Line::styled("  and more", dim));
                    }
                }
            }

            lines.push(Line::from(""));
            let mut cursor = None;
            if let Some(text) = &shown.typing {
                cursor = Some((7 + text.chars().count() as u16, lines.len() as u16));
                lines.push(Line::from(format!("  New: {text}")));
            } else {
                let colour = if shown.failed {
                    Color::LightRed
                } else {
                    Color::Green
                };
                lines.push(Line::styled(
                    format!("  {}", shown.message),
                    Style::new().fg(colour),
                ));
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
        shown.screen = Some(screen);
    });
}

/// Shows what became of a command: the plugin's sentence, or its refusal.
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

/// Reads the list again. One read at a time; the newest answer wins.
async fn reload() {
    let watcher = READ.with(Watcher::clone);
    let read = watcher
        .run(|| async {
            let page = plugin().items(Page::first(ROWS)).await?;
            with(|shown| {
                shown.more = page.page_info.has_next_page;
                let items: Vec<Item> = page.edges.into_iter().map(|edge| edge.node).collect();
                shown.selected = shown.selected.min(items.len().saturating_sub(1));
                shown.items = Some(items);
            });
            Ok(())
        })
        .await;
    if let Err(error) = read {
        say(Err(error));
    }
    redraw();
}

/// The item the arrow is on.
fn selected() -> Option<Item> {
    with(|shown| {
        shown
            .items
            .as_ref()
            .and_then(|items| items.get(shown.selected).cloned())
    })
}

pub struct View;

/// What the terminal client tells a view: its size, keys, the pointer.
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
            term::client().hint(HINT.to_string());
            reload().await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // For a request another app made that the person must decide here.
        // This app has none.
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();

        // While a new item is being typed, keys go into its text.
        if with(|shown| shown.typing.is_some()) {
            match code {
                "Esc" => with(|shown| shown.typing = None),
                "Enter" => {
                    let text = with(|shown| shown.typing.take()).unwrap_or_default();
                    term::client().hint(HINT.to_string());
                    say(Ok("Adding…".to_string()));
                    say(plugin().add(text).await);
                    reload().await;
                    return Ok(());
                }
                "Backspace" => with(|shown| {
                    if let Some(text) = &mut shown.typing {
                        text.pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|shown| {
                    if let Some(text) = &mut shown.typing {
                        text.push_str(c);
                    }
                }),
                _ => {}
            }
            term::client().hint(
                with(|shown| {
                    if shown.typing.is_some() {
                        TYPING_HINT
                    } else {
                        HINT
                    }
                })
                .to_string(),
            );
            redraw();
            return Ok(());
        }

        match code {
            // Esc at the top level leaves the view: the way back is never
            // taken away from the person.
            "Esc" | "q" => term::client().quit(),
            "a" => {
                with(|shown| shown.typing = Some(String::new()));
                term::client().hint(TYPING_HINT.to_string());
            }
            "Up" | "k" => with(|shown| shown.selected = shown.selected.saturating_sub(1)),
            "Down" | "j" => with(|shown| {
                let last = shown
                    .items
                    .as_ref()
                    .map_or(0, |items| items.len().saturating_sub(1));
                shown.selected = (shown.selected + 1).min(last);
            }),
            // A line that was pointed at: the client sends it as a key.
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    with(|shown| shown.selected = row);
                }
            }
            " " | "d" => {
                if let Some(item) = selected() {
                    if item.done {
                        say(Ok("That is done already. Press x to remove it.".to_string()));
                    } else {
                        say(plugin().done(item.id).await);
                        reload().await;
                    }
                }
            }
            "x" => {
                if let Some(item) = selected() {
                    say(plugin().remove(item.id).await);
                    reload().await;
                }
            }
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

/// What the plugin tells its views.
impl EventsHandler for View {
    async fn changed(&self) -> Result<()> {
        reload().await;
        Ok(())
    }
}

// Makes this crate a view. A message from the host is the screen's (a key,
// a size); any other is an event from the app's plugin.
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
