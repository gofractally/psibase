//! Profiles on a terminal: `profiles`'s `/cli/cli.wasm`.
//!
//! Two things: what the user says of themselves (and changing it), and
//! which apps were let read profiles (and taking that back). What it shows
//! it reads through TWO LIVE QUERIES on its own app's plugin, kept open
//! for as long as the view is: each is answered again when what it selects
//! changes, and the view draws the answer. It reads nothing again itself.

pub mod model;
pub mod queries;

use model::{Ask, Heard, Kind, Model};
use profiles_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    model: Model,
    /// The two live queries, for as long as the view is open.
    watches: Vec<live::Watch>,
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

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        let (rows, cursor) = model::lines(&b.model);
        screen.draw(|frame| {
            let area = frame.area();
            let lines: Vec<Line> = rows
                .iter()
                .map(|row| {
                    Line::styled(
                        row.text.clone(),
                        match row.kind {
                            Kind::Plain => Style::new(),
                            Kind::Head => Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                            Kind::Dim => Style::new().fg(Color::DarkGray),
                            Kind::Bold => Style::new().add_modifier(Modifier::BOLD),
                            Kind::Good => Style::new().fg(Color::Green),
                            Kind::Bad => Style::new().fg(Color::LightRed),
                        },
                    )
                })
                .collect();
            for (line, row) in rows.iter().enumerate() {
                if let (Some(key), true) = (&row.hit, (line as u16) < area.height) {
                    term::hit(
                        ratatui::layout::Rect::new(area.x, area.y + line as u16, area.width, 1),
                        key.clone(),
                    );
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
    term::client().hint(with(|b| b.model.hint()).to_string());
}

/// Opens the view's live queries: every answer is put into the model and
/// drawn. Kept until the view ends.
fn watch() {
    let app = host::service();
    let me = queries::me::Variables {}
        .request()
        .expect("a query without parameters");
    let decisions = queries::decisions::Variables {}
        .request()
        .expect("a query without parameters");
    let watches = vec![
        live::watch(&app, me, |item| {
            with(|b| b.model.me(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
        live::watch(&app, decisions, |item| {
            with(|b| b.model.decisions(item.map_err(|e| e.text().to_string())));
            redraw();
        }),
    ];
    with(|b| b.watches = watches);
}

fn words<T>(result: Result<T>) -> std::result::Result<(), String> {
    result.map(|_| ()).map_err(|e| e.text().to_string())
}

/// Does what the model asks of the plugin, and tells the model what became
/// of it. Nothing is read here: the live queries say what changed.
async fn run(asks: Vec<Ask>) {
    for ask in asks {
        let heard = match ask {
            Ask::Leave => {
                term::client().quit();
                continue;
            }
            // (The three that send a transaction: a failure goes to the
            // model as it came, its kind with its words. The model tells a
            // refusal for want of fuel by the kind.)
            Ask::Save { display_name, bio } => Heard::Saved(
                plugin()
                    .save(Some(api::Words { display_name, bio }), None)
                    .await
                    .map(|_| ()),
            ),
            Ask::RemovePicture => {
                Heard::PictureRemoved(plugin().remove_picture().await.map(|_| ()))
            }
            // (The host's own chooser; the plugin reads the file from the
            // host. This view is told only whether a picture was set.)
            Ask::ChoosePicture => Heard::PictureChosen(plugin().choose_picture().await),
            Ask::Grant { app } => Heard::Granted {
                result: words(plugin().grant(app.clone()).await),
                app,
            },
            Ask::AskAgain { app } => Heard::AskedAgain {
                result: words(plugin().ask_again(app.clone()).await),
                app,
            },
            Ask::Revoke { app } => Heard::Revoked {
                result: words(plugin().revoke(app.clone()).await),
                app,
            },
            Ask::Answer { id, app, allow } => Heard::Answered {
                result: words(plugin().answer_request(id, allow).await),
                app,
                allow,
            },
        };
        with(|b| b.model.heard(heard));
        redraw();
    }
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
        if first {
            watch();
        }
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, request: String) -> Result<()> {
        // The client brought this view to the front for a request: what it
        // is, is in the live answer of the requests that wait.
        with(|b| b.model.present(&request));
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|b| b.model.press(key.code.as_str(), key.ctrl));
        redraw();
        run(asks).await;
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
            // (The plugin's events: this view reads through its live queries.)
            Ok(Vec::new())
        }
    },
}
