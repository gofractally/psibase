//! THE VIEW AS A MODULE of the terminal client: the drawing, the live
//! queries it keeps open, the intents it sends, and the module's exports.
//! (Behind the feature `module`, on by default: a chain test that links the
//! view's model beside the exchange's plugin turns it off, because two
//! modules' exports cannot be in one wasm.)

use crate::model::{self, Ask, Model, Slot};
use ex_client_api as api;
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
    [
        ("b   ", "b"),
        ("s   ", "s"),
        ("p   ", "p"),
        ("c   ", "c"),
        ("C   ", "C"),
        ("l   ", "l"),
        ("d   ", "d"),
        ("w   ", "w"),
        ("e   ", "e"),
        ("x   ", "x"),
        ("t   ", "t"),
        ("k   ", "k"),
        ("Enter   ", "Enter"),
        ("Esc   ", "Esc"),
    ]
    .into_iter()
    .find(|(start, _)| line.starts_with(start))
    .map(|(_, key)| key)
}

fn redraw() {
    let (lines, detail, hint, failed, said) = with(|m| {
        let lines = model::lines(m);
        let detail = model::detail(m, &lines);
        (lines, detail, m.hint(), m.failed, !m.message.is_empty())
    });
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
                        (_, true) => Line::styled(
                            line.clone(),
                            Style::new().fg(if failed {
                                Color::LightRed
                            } else {
                                Color::Green
                            }),
                        ),
                        _ if line.starts_with(model::NOT_LIVE) => {
                            Line::styled(line.clone(), Style::new().fg(Color::Yellow))
                        }
                        // (What failed a read, as it came: no word of a person's.)
                        _ if detail == Some(at) => {
                            Line::styled(line.clone(), Style::new().fg(Color::DarkGray))
                        }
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
                // (A press of Enter that waited for this answer goes with it: `Model::due`.)
                let due = with(|m| {
                    m.item(slot, item.map_err(|e| e.text().to_string()));
                    m.due()
                });
                redraw();
                // (Not inside this watch's own call: the watches are held while they are changed.)
                pcp::rt::spawn(async {
                    watch();
                    run(due).await;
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
            Ask::Take {
                market,
                side,
                amount,
                worst_price,
                at_least,
            } => {
                p.take(market, side, amount, worst_price, at_least, None)
                    .await
            }
            Ask::Cancel(order) => p.cancel(order).await,
            Ask::CancelAll(market) => p.cancel_all(market).await,
            Ask::Claim(order) => p.claim(order).await,
            Ask::PlaceStop(stop) => p.place_stop(stop).await,
            Ask::SendStop { id, .. } => p.send_stop(id).await,
            Ask::CancelStop(id) => p.cancel_stop(id).await,
            Ask::DismissStop(id) => p.dismiss_stop(id).await,
            // THE ONE QUESTION: the host puts it; its answer is whether the person's switch is on now.
            Ask::AllowAuto => {
                let answer = p.allow_auto().await;
                with(|m| m.allowed(answer.map_err(|e| crate::model::failed(e.kind(), e.text()))));
                redraw();
                continue;
            }
            Ask::Deposit { token, amount } => {
                p.deposit(token, amount, "SPOT".into(), None, false).await
            }
            Ask::Withdraw { token, amount } => p.withdraw(token, amount).await,
            Ask::EnterPool {
                market,
                base,
                quote,
                at_least,
            } => p.enter_pool(market, base, quote, at_least).await,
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
        with(|m| m.heard(receipt.map_err(|e| crate::model::failed(e.kind(), e.text()))));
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
        with(|m| {
            m.cols = cols;
            m.signed_in(&host::user())
        });
        watch();
        redraw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let asks = with(|m| {
            m.now = (pcp::now_ms() / 1000) as u32;
            m.press(key.code.as_str())
        });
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
