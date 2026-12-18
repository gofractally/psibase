//! The exchange on a terminal: `ex`'s `/cli/cli.wasm`.
//!
//! The same view as the exchange's page (packages/user/Ex/ui), in the same
//! words: the markets, one market (its book, its tape, its last price),
//! order entry (limit or market, any price, where it rests), the person's
//! open orders, balances, the pool (enter, exit) and history. What is shown
//! and what each key does is `model` (no terminal in it; tests/screen.rs).
//! Here: the drawing, and the exchange's client plugin behind the model.
//!
//! WHAT IT SHOWS it reads through LIVE QUERIES on its own app's plugin
//! (`queries`), each kept open for as long as the screen that shows it is:
//! each is answered again when what it selects changes, and the view draws
//! the answer. It reads nothing again itself, has no timer and takes no
//! event to read by. WHAT THE PERSON DOES goes to the same plugin as an
//! intent, which signs and sends as it does for the page: the view holds no
//! key, calls no other app, and reaches no node.

pub mod model;
pub mod queries;

use ex_client_api as api;
use model::{Ask, Model, Slot};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

thread_local! {
    static MODEL: RefCell<Model> = RefCell::new(Model::default());
    static SCREEN: RefCell<Option<Screen>> = const { RefCell::new(None) };
    /// The live queries open: which, the request each was opened with, and its watch.
    static WATCHES: RefCell<Vec<(Slot, Vec<u8>, live::Watch)>> = const { RefCell::new(Vec::new()) };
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
    [("b   ", "b"), ("s   ", "s"), ("p   ", "p"), ("c   ", "c"), ("l   ", "l"), ("d   ", "d"), ("w   ", "w"), ("e   ", "e"), ("x   ", "x"), ("t   ", "t"), ("k   ", "k"), ("Enter   ", "Enter")]
        .into_iter()
        .find(|(start, _)| line.starts_with(start))
        .map(|(_, key)| key)
}

fn redraw() {
    let (lines, hint, failed, said) = with(|m| (model::lines(m), m.hint(), m.failed, !m.message.is_empty() || m.wallet.is_some()));
    SCREEN.with(|screen| {
        let mut screen = screen.borrow_mut();
        let Some(screen) = screen.as_mut() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let last = lines.len().saturating_sub(1);
            let styled: Vec<Line> = lines
                .iter()
                .enumerate()
                .map(|(at, line)| {
                    if let Some(key) = key_of(line).filter(|_| (at as u16) < area.height) {
                        term::hit(Rect::new(area.x, area.y + at as u16, area.width, 1), key);
                    }
                    match (at, said && at == last) {
                        (0, _) => Line::styled(line.clone(), head),
                        (_, true) => Line::styled(line.clone(), Style::new().fg(if failed { Color::LightRed } else { Color::Green })),
                        _ if line.starts_with(model::NOT_LIVE) => Line::styled(line.clone(), Style::new().fg(Color::Yellow)),
                        _ => Line::from(line.clone()),
                    }
                })
                .collect();
            frame.render_widget(Paragraph::new(styled), area);
        });
    });
    term::client().hint(hint.to_string());
}

/// Opens the live queries the screen shown needs and withdraws the ones it
/// no longer does: every answer is put into the model and drawn. An answer
/// may change what is needed (a price read: its preview), so this follows it.
fn watch() {
    let wanted = with(|m| m.wanted());
    let app = host::service();
    WATCHES.with(|held| {
        let mut held = held.borrow_mut();
        held.retain(|(slot, request, _)| wanted.iter().any(|(s, r)| s == slot && r == request));
        for (slot, request) in wanted {
            if held.iter().any(|(s, _, _)| *s == slot) {
                continue;
            }
            let watch = live::watch(&app, request.clone(), move |item| {
                with(|m| m.item(slot, item.map_err(|e| e.text().to_string())));
                redraw();
                // (Not inside this watch's own call: the watches are held while they are changed.)
                pcp::rt::spawn(async {
                    watch();
                    Ok(())
                });
            });
            held.push((slot, request, watch));
        }
    });
}

/// Does what the model asks of the plugin, and tells the model what became
/// of it. Nothing is read here: the live queries say what changed.
async fn run(asks: Vec<Ask>) {
    for ask in asks {
        let p = plugin();
        let receipt = match ask {
            Ask::PlaceLimit(order) => p.place_limit(order).await,
            Ask::Take { market, side, amount, worst_price, at_least } => p.take(market, side, amount, worst_price, at_least).await,
            Ask::Cancel(order) => p.cancel(order).await,
            Ask::Claim(order) => p.claim(order).await,
            Ask::Deposit { token, amount } => p.deposit(token, amount, "SPOT".into(), None, false).await,
            Ask::Withdraw { token, amount } => p.withdraw(token, amount).await,
            Ask::EnterPool { market, base, quote, at_least } => p.enter_pool(market, base, quote, at_least).await,
            Ask::ExitPool { market, shares } => p.exit_pool(market, shares, 0, 0).await,
            Ask::Refresh => {
                let _ = p.refresh().await;
                continue;
            }
            Ask::Leave => {
                term::client().quit();
                continue;
            }
        };
        with(|m| m.heard(receipt.map_err(|e| e.text().to_string())));
        redraw();
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        SCREEN.with(|screen| {
            let mut screen = screen.borrow_mut();
            match screen.as_mut() {
                Some(screen) => screen.resize(cols, rows),
                None => *screen = Some(Screen::new(cols, rows)),
            }
        });
        with(|m| m.signed_in(&host::user()));
        watch();
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|m| m.press(key.code.as_str()));
        watch();
        redraw();
        run(asks).await;
        watch();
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
            // (Nobody else has anything to tell this view: it reads through its live queries.)
            Ok(Vec::new())
        }
    },
}
