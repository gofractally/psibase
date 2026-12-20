//! Nifty on a terminal: `nft`'s `/cli/cli.wasm`.
//!
//! One screen of three lists: the NFTs the account owns (give one, take
//! an offer back, burn one), those offered to it (accept one), and the
//! issuers whose NFTs it accepts at once (add one, stop one); and making
//! a new NFT.
//!
//! What it shows it reads through ONE LIVE QUERY on its own app's plugin,
//! kept open for as long as the view is: it is answered again when what
//! it selects changes, and the view draws the answer. It reads nothing
//! itself. What the person does is an intent of the plugin's ([`intent`]).

pub mod model;
pub mod queries;

use model::{Ask, Kind, Model};
use nft_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use psio::interface::Caller;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    model: Model,
    /// The live query, for as long as the view is open.
    watch: Option<live::Watch>,
    /// The first line of the lists that is in sight.
    offset: usize,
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

/// WHAT EACH THING THE MODEL ASKS IS OF THE PLUGIN: one call of its
/// interface, with these arguments. None: leaving, which is no call.
/// (Accepting and taking back say no memo.)
pub fn intent<C: Caller>(plugin: &api::api::Proxy<C>, ask: &Ask) -> Option<C::Output<String>> {
    Some(match ask.clone() {
        Ask::Leave => return None,
        Ask::Mint => plugin.mint(),
        Ask::Give { id, to, memo } => plugin.give(id, to, memo),
        Ask::Take { id } => plugin.take(id, String::new()),
        Ask::TakeBack { id } => plugin.take_back(id, String::new()),
        Ask::Burn { id } => plugin.burn(id),
        Ask::AutoAccept { issuer, on } => plugin.set_auto_accept(issuer, on),
    })
}

fn style(kind: Kind) -> Style {
    match kind {
        Kind::Plain => Style::new(),
        Kind::Head => Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        Kind::Dim => Style::new().fg(Color::DarkGray),
        Kind::Bold => Style::new().add_modifier(Modifier::BOLD),
        Kind::Good => Style::new().fg(Color::Green),
        Kind::Bad => Style::new().fg(Color::LightRed),
        Kind::Warn => Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        // The style kept for the names of accounts, as in every terminal view.
        Kind::Name => Style::new()
            .fg(Color::LightMagenta)
            .add_modifier(Modifier::BOLD),
    }
}

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        let shown = model::lines(&b.model);
        // The lists' lines that are in sight, between the title and the foot.
        let (offset, count) = model::window(&shown, b.offset, usize::from(screen.size().1));
        b.offset = offset;
        let rows: Vec<&model::Row> = shown
            .head
            .iter()
            .chain(&shown.body[offset..offset + count])
            .chain(&shown.foot)
            .collect();
        let cursor = shown
            .cursor
            .map(|(x, line)| (x, (shown.head.len() + count) as u16 + line));
        screen.draw(|frame| {
            let area = frame.area();
            let lines: Vec<Line> = rows
                .iter()
                .map(|row| {
                    Line::from(
                        row.parts
                            .iter()
                            .map(|(kind, text)| Span::styled(text.clone(), style(*kind)))
                            .collect::<Vec<_>>(),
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
    term::client().hint(with(|b| b.model.hint()));
}

/// Opens the view's live query: every answer is put into the model and
/// drawn. Kept until the view ends.
fn watch() {
    let request = queries::mine::Variables {}
        .request()
        .expect("a query without parameters");
    let watch = live::watch(&host::service(), request, |item| {
        with(|b| b.model.mine(item.map_err(|e| e.text().to_string())));
        redraw();
    });
    with(|b| b.watch = Some(watch));
}

/// Has the plugin do what the model asks, and tells the model what became
/// of it: done, or why not as the plugin worded it. Nothing is read here:
/// the live query says what changed.
async fn run(asks: Vec<Ask>) {
    for ask in asks {
        let Some(call) = intent(&plugin(), &ask) else {
            term::client().quit();
            continue;
        };
        let result = call.await.map(|_| ()).map_err(|e| e.text().to_string());
        with(|b| b.model.heard(ask, result));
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

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // (The nft app asks the person nothing of its own in a view.)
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
            // (The plugin's events: this view reads through its live query.)
            Ok(Vec::new())
        }
    },
}
