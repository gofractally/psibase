//! psi on a terminal: `psi`'s `/cli/cli.wasm`.
//!
//! One screen: the bond pools of the closing that is open and the day's
//! btc pool (pay in), what is the person's own (take bonds, redeem, take
//! out), the budget's lines (pay one what it is due) and psi's totals.
//!
//! What it shows it reads through TWO LIVE QUERIES on its own app's
//! plugin, kept open for as long as the view is: each is answered again
//! when what it selects changes, and the view draws the answer. It reads
//! nothing itself. The first is of a TIME, the view's clock when it asked:
//! the plugin says what is open then. When the clock has passed what that
//! answer was told (the closing, the day), the view asks again with the
//! time it is now ([`model::Model::ask_again`]).
//!
//! A third is open only while an amount stands typed for a pool: what
//! that payment would buy as the pool stands ([`model::Model::ask_quote`]).
//! The view works none of it out.

pub mod model;
pub mod queries;

use model::{Ask, Kind, Model, Refusal};
use psi_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    model: Model,
    /// The live query of what everybody sees, for the time it was asked
    /// about; replaced when the view asks about a later time.
    public: Option<live::Watch>,
    /// The live query of the person's own.
    mine: Option<live::Watch>,
    /// The live query of what the amount typed would buy, while one stands typed.
    quote: Option<live::Watch>,
    /// The live query of where every psi is.
    supply: Option<live::Watch>,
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
        let (rows, cursor) = model::lines(&b.model);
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

/// The view's clock is read; where the model then wants what everybody
/// sees asked about again (the first time; the closing or the day it
/// shows is over; what the lines are due has grown old), the query is
/// opened for the time it is now, in place of the one before. Then the
/// view asks to be woken to do this again.
fn tick() {
    let now = pcp::now_ms() / 1000;
    let again = with(|b| {
        b.model.clock(now);
        b.model.ask_again()
    });
    if let Some(at) = again {
        let request = queries::public::Variables { now: at }
            .request()
            .expect("a time is a number");
        // (The query before is let go of when its watch is replaced.)
        let watch = live::watch(&host::service(), request, |item| {
            with(|b| b.model.public(item.map_err(|e| e.text().to_string())));
            shown();
        });
        with(|b| {
            b.public = Some(watch);
            b.model.asked(at);
        });
    }
    ask_quote();
    term::client().wake(with(|b| b.model.wake_in()));
}

/// Where the amount typed for a pool is no longer the one the plugin was
/// asked about, it is asked about the one that stands now: a live query of
/// what it would buy, in place of the one before, kept open while that
/// amount stands (the pool may be paid into meanwhile).
fn ask_quote() {
    let Some(change) = with(|b| b.model.ask_quote()) else {
        return;
    };
    // (The query before is let go of: its watch is dropped.)
    with(|b| b.quote = None);
    let Some(asked) = change else {
        return;
    };
    let request = match asked.term {
        Some(term) => queries::quote::Variables {
            now: asked.at,
            term,
            amount: asked.amount,
        }
        .request(),
        None => queries::btc_quote::Variables {
            now: asked.at,
            amount: asked.amount,
        }
        .request(),
    }
    .expect("a time, a term and an amount are numbers");
    let watch = live::watch(&host::service(), request, move |item| {
        with(|b| {
            b.model
                .quoted(asked, item.map_err(|e| e.text().to_string()))
        });
        shown();
    });
    with(|b| b.quote = Some(watch));
}

/// An answer came: it is drawn against the time it is now, and the view
/// asks to be woken as what is on screen now needs (an answer may be the
/// first to say a time that is counted down to). Nothing is asked of the
/// plugin here: that is [`tick`]'s, at the next wake or key.
fn shown() {
    with(|b| b.model.clock(pcp::now_ms() / 1000));
    redraw();
    term::client().wake(with(|b| b.model.wake_in()));
}

/// Opens the live query of the person's own: every answer is put into the
/// model and drawn. Kept until the view ends.
fn watch_mine() {
    let request = queries::mine::Variables {}
        .request()
        .expect("a query without parameters");
    let watch = live::watch(&host::service(), request, |item| {
        with(|b| b.model.mine(item.map_err(|e| e.text().to_string())));
        shown();
    });
    with(|b| b.mine = Some(watch));
}

/// Opens the live query of where every psi is, the same way.
fn watch_supply() {
    let request = queries::supply::Variables {}
        .request()
        .expect("a query without parameters");
    let watch = live::watch(&host::service(), request, |item| {
        with(|b| b.model.supply(item.map_err(|e| e.text().to_string())));
        shown();
    });
    with(|b| b.supply = Some(watch));
}

fn refusal<T>(result: Result<T>) -> std::result::Result<(), Refusal> {
    result.map(|_| ()).map_err(|e| {
        // The wallet has to ask the person first: said plainly; the
        // request's id is the wallet's business and is not shown.
        if e.kind() == pcp::kind::NEEDS_USER {
            Refusal::NeedsUser
        } else {
            Refusal::Words(e.text().to_string())
        }
    })
}

/// Does what the model asks of the plugin, and tells the model what became
/// of it. Nothing is read here: the live queries say what changed.
async fn run(asks: Vec<Ask>) {
    for ask in asks {
        let result = match ask.clone() {
            Ask::Leave => {
                term::client().quit();
                continue;
            }
            Ask::Bid { term, amount } => refusal(plugin().bid(term, amount).await),
            Ask::BidBtc { amount } => refusal(plugin().bid_btc(amount).await),
            Ask::Claim { closing, term } => refusal(plugin().claim(closing, term).await),
            Ask::Redeem { closing, term } => refusal(plugin().redeem(closing, term).await),
            Ask::RedeemBonds { maturity, amount } => {
                refusal(plugin().redeem_bonds(maturity, amount).await)
            }
            Ask::ClaimDay { day } => refusal(plugin().claim_day(day).await),
            Ask::PayLine { id } => refusal(plugin().pay_line(id).await),
            Ask::TakeOut { token, amount } => refusal(plugin().take_out(token, amount).await),
        };
        with(|b| b.model.heard(ask, result));
        tick();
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
            watch_mine();
            watch_supply();
        }
        tick();
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // (psi asks the person nothing of its own: the wallet asks, in
        // its own view.)
        tick();
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|b| b.model.press(key.code.as_str(), key.ctrl));
        // (The client took the pending wake back with the key: `tick` asks anew.)
        tick();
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
        if m.from == pcp::envelope::HOST && m.method == term::TICK {
            // The clock moved on: the countdowns, and what is open now.
            tick();
            redraw();
            Ok(Vec::new())
        } else if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            // (The plugin's events: this view reads through its live queries.)
            Ok(Vec::new())
        }
    },
}
