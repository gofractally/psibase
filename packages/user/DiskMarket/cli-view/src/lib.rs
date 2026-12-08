//! The market in the price of disk on a terminal: `diskmarket`'s
//! `/cli.view.wasm`.
//!
//! One screen: the index and the pool's prices, what the signed-in
//! account holds, and a line to buy or sell a claim on the price of
//! disk. It asks its own app's plugin and nothing else. A trade is
//! quoted first (Enter) and sent by a second Enter; the question before
//! anything is signed is the client's.

use diskmarket_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

struct Desk {
    screen: Option<Screen>,
    market: Option<api::MarketView>,
    position: Option<api::PositionView>,
    /// Why the market or the holdings could not be read.
    failed_to_read: Option<String>,
    /// The claim that gains when disk gets dearer (LONG), or the other.
    long: bool,
    buy: bool,
    /// MB, as typed.
    amount: String,
    quote: Option<api::QuoteView>,
    message: String,
    failed: bool,
}

impl Default for Desk {
    fn default() -> Self {
        Desk { screen: None, market: None, position: None, failed_to_read: None, long: true, buy: true, amount: String::new(), quote: None, message: String::new(), failed: false }
    }
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::new(Desk::default());
}

fn with<R>(f: impl FnOnce(&mut Desk) -> R) -> R {
    DESK.with(|d| f(&mut d.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "type MB, Enter: the price, Enter again: trade   Tab: which claim   Up/Down: buy or sell   c: collect   r: read again   Esc: leave";

fn side(long: bool) -> &'static str {
    if long {
        "gains when disk gets dearer (LONG)"
    } else {
        "gains when disk gets cheaper (SHORT)"
    }
}

fn claim_line(name: &str, c: &api::ClaimView, token: &str) -> String {
    format!("  {name:<38} {} MB   cost {} a MB   worth {} {token}   {}", c.amount, c.average_cost, c.value, c.gain)
}

fn redraw() {
    with(|d| {
        let Some(mut screen) = d.screen.take() else { return };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let red = Style::new().fg(Color::LightRed);
            let mut lines = vec![Line::styled("The price of disk", head), Line::from("")];
            if let Some(why) = &d.failed_to_read {
                lines.push(Line::styled(format!("  The market could not be read: {why}"), red));
            }
            if let Some(m) = &d.market {
                let t = &m.token;
                if !m.started {
                    lines.push(Line::styled("  The market has not started: the first trade or funding starts it.", dim));
                }
                lines.push(Line::from(format!("  Index {} {t} a MB ({} average)   now {}   cap {}", m.index, m.index_window, m.spot, m.cap)));
                lines.push(Line::from(format!("  Period {} ends in {}", m.period, m.ends_in)));
                lines.push(Line::from(""));
                lines.push(Line::from(format!("  A claim that {:<38} {} {t} a MB", side(true), m.long_price)));
                lines.push(Line::from(format!("  A claim that {:<38} {} {t} a MB", side(false), m.short_price)));
                lines.push(Line::styled(
                    format!("  The pool holds {} {t}. Fees it kept: {} in 30 days, {} in all. Its fee on a trade: {}.", m.pool_value, m.fees_30d, m.fees_earned, m.fee),
                    dim,
                ));
                lines.push(Line::from(""));
                match &d.position {
                    Some(p) if p.signed_in => {
                        lines.push(Line::styled("You", head));
                        lines.push(Line::from(format!("  Funds at the market {} {t}", p.funds)));
                        if p.long.held {
                            lines.push(Line::from(claim_line(side(true), &p.long, t)));
                        }
                        if p.short.held {
                            lines.push(Line::from(claim_line(side(false), &p.short, t)));
                        }
                        if !p.long.held && !p.short.held {
                            lines.push(Line::styled("  You hold no claim on the price of disk.", dim));
                        }
                        if p.funds_the_pool {
                            lines.push(Line::from(format!("  Your part of the pool {}   worth {} {t}   paid {}   gain so far {}", p.part, p.share_value, p.share_cost, p.share_gain)));
                        }
                        if p.unsettled > 0 {
                            lines.push(Line::from(format!("  A settlement paid you {} {t}: c collects it.", p.settlement_payment)));
                        }
                        if !p.cost_known {
                            lines.push(Line::styled("  You have more history than was read: the costs are of the newest part.", dim));
                        }
                    }
                    _ => lines.push(Line::styled("  Sign in to see what you hold and to trade.", dim)),
                }
                lines.push(Line::from(""));
                lines.push(Line::from(format!("  {} a claim that {}", if d.buy { "Buy" } else { "Sell" }, side(d.long))));
                lines.push(Line::from(format!("  MB of disk   {}", d.amount)));
                if let Some(q) = &d.quote {
                    lines.push(Line::from(format!("  {}", q.sentence)));
                    if q.possible {
                        lines.push(Line::styled("  Enter sends it, for at most 1% worse than this.", dim));
                    }
                }
            }
            lines.push(Line::styled(format!("  {}", d.message), if d.failed { red } else { Style::new().fg(Color::Green) }));
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        });
        d.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|d| match result {
        Ok(text) => {
            d.message = text;
            d.failed = false;
        }
        Err(error) => {
            d.message = error.text().to_string();
            d.failed = true;
        }
    });
    redraw();
}

/// Reads the market, and what the account holds if somebody is signed in.
async fn load() {
    match plugin().market().await {
        Ok(market) => with(|d| {
            d.market = Some(market);
            d.failed_to_read = None;
        }),
        Err(error) => with(|d| d.failed_to_read = Some(error.text().to_string())),
    }
    redraw();
    if host::user().is_empty() {
        with(|d| d.position = None);
        return;
    }
    match plugin().position().await {
        Ok(position) => with(|d| d.position = Some(position)),
        Err(error) => with(|d| {
            d.position = None;
            d.failed_to_read = Some(error.text().to_string());
        }),
    }
    redraw();
}

fn side_word(long: bool) -> String {
    if long { api::LONG } else { api::SHORT }.to_string()
}

async fn price() {
    let (long, buy, amount) = with(|d| (d.long, d.buy, d.amount.clone()));
    match plugin().quote(side_word(long), buy, amount).await {
        Ok(quote) => {
            with(|d| {
                d.quote = Some(quote);
                d.message.clear();
            });
            redraw();
        }
        Err(error) => {
            with(|d| d.quote = None);
            say(Err(error));
        }
    }
}

async fn trade() {
    let (long, buy, amount) = with(|d| (d.long, d.buy, d.amount.clone()));
    say(Ok("Sending…".to_string()));
    let result = plugin().trade(side_word(long), buy, amount, String::new()).await;
    with(|d| d.quote = None);
    say(result.map(|r| format!("Done  ·  transaction {}…", r.id.chars().take(12).collect::<String>())));
    load().await;
}

async fn collect() {
    say(Ok("Collecting…".to_string()));
    let result = plugin().collect().await;
    say(result.map(|r| r.sentence));
    load().await;
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|d| match &mut d.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                d.screen = Some(Screen::new(cols, rows));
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
        // This app presents nothing for another app's request.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let quoted = with(|d| d.quote.as_ref().is_some_and(|q| q.possible));
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "Tab" | "BackTab" => with(|d| {
                d.long = !d.long;
                d.quote = None;
            }),
            "Up" | "Down" => with(|d| {
                d.buy = !d.buy;
                d.quote = None;
            }),
            "Enter" if quoted => trade().await,
            "Enter" => price().await,
            "c" => collect().await,
            "r" => load().await,
            "Backspace" => with(|d| {
                d.amount.pop();
                d.quote = None;
            }),
            c if c.chars().count() == 1 && !key.ctrl && c.chars().all(|ch| ch.is_ascii_digit() || ch == '.' || ch == ',') => with(|d| {
                d.amount.push_str(c);
                d.quote = None;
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
        // The client's messages only: the market's plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
