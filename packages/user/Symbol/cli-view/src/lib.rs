//! The symbol market on a terminal: `symbol`'s `/cli.view.wasm`.
//!
//! One screen: a name, what it costs now, and buying it for a token the
//! user owns. It asks its own app's plugin and nothing else; the payment
//! is the wallet's plugin's to add, which symbol's plugin asks for, and
//! the question before anything is signed is the client's.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use symbol_client_api as api;

#[derive(Default)]
struct Market {
    screen: Option<Screen>,
    /// The name, and the number of the token to put it on.
    fields: [String; 2],
    focus: usize,
    quote: Option<api::Quote>,
    /// The user's symbols that are on no token.
    free: Vec<String>,
    message: String,
    failed: bool,
}

thread_local! {
    static MARKET: RefCell<Market> = RefCell::new(Market::default());
}

fn with<R>(f: impl FnOnce(&mut Market) -> R) -> R {
    MARKET.with(|m| f(&mut m.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "type a name, Enter: its price   Tab: the token   Enter there: buy   Esc: leave";

fn redraw() {
    with(|m| {
        let Some(mut screen) = m.screen.take() else { return };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let mut lines = vec![
                Line::styled("Symbols", head),
                Line::from(""),
                Line::from(format!("  Name    {}", m.fields[0])),
                Line::from(format!("  Token   {}", m.fields[1])),
                Line::from(""),
            ];
            match &m.quote {
                None => lines.push(Line::styled("  A symbol is 3 to 7 letters. It is bought for a token you own.", dim)),
                Some(q) if q.taken => lines.push(Line::from(format!("  {} is taken.", q.symbol.to_uppercase()))),
                Some(q) if !q.on_sale || !q.open => {
                    lines.push(Line::from(format!("  Symbols of {} letters are not for sale now.", q.symbol.len())))
                }
                Some(q) => {
                    lines.push(Line::from(format!(
                        "  {} costs {} now, in the smallest unit of token #{}.",
                        q.symbol.to_uppercase(),
                        q.price,
                        q.token_id
                    )));
                    lines.push(Line::styled("  The price moves with demand. Enter on Token buys it for at most that.", dim));
                }
            }
            lines.push(Line::from(""));
            if !m.free.is_empty() {
                lines.push(Line::styled(format!("  Yours, on no token: {}", m.free.join(", ").to_uppercase()), dim));
            }
            let colour = if m.failed { Color::LightRed } else { Color::Green };
            lines.push(Line::styled(format!("  {}", m.message), Style::new().fg(colour)));
            // The two fields can be pointed at (lines 2 and 3): `field:N`.
            for field in 0..2u16 {
                if 2 + field < area.height {
                    term::hit(Rect::new(area.x, area.y + 2 + field, area.width, 1), format!("field:{field}"));
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            let x = 10 + m.fields[m.focus].chars().count() as u16;
            if area.height > 3 {
                frame.set_cursor_position((Rect::from(area).x + x, area.y + 2 + m.focus as u16));
            }
        });
        m.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|m| match result {
        Ok(text) => {
            m.message = text;
            m.failed = false;
        }
        Err(error) => {
            m.message = error.text().to_string();
            m.failed = true;
        }
    });
    redraw();
}

async fn load_free() {
    if let Ok(page) = plugin().free_symbols(Page::first(20)).await {
        with(|m| m.free = page.edges.into_iter().map(|e| e.node.symbol).collect());
    }
}

async fn price() {
    let name = with(|m| m.fields[0].clone());
    match plugin().quote(name).await {
        Ok(quote) => {
            with(|m| {
                m.quote = Some(quote);
                m.message.clear();
                m.focus = 1;
            });
            redraw();
        }
        Err(error) => {
            with(|m| m.quote = None);
            say(Err(error));
        }
    }
}

async fn buy() {
    let (name, token, most) = with(|m| (m.fields[0].clone(), m.fields[1].clone(), m.quote.as_ref().map(|q| q.price.clone())));
    let Some(most) = most else { return say(Err(pcp::Error::new("Enter on the name first: its price"))) };
    let Ok(token) = token.trim().parse::<u32>() else { return say(Err(pcp::Error::new("Token: the number of a token you own"))) };
    say(Ok("Buying…".to_string()));
    let result = plugin().buy(token, name.clone(), most).await;
    say(result.map(|id| format!("Bought {} for token #{token}  ·  transaction {}…", name.to_uppercase(), id.chars().take(12).collect::<String>())));
    with(|m| m.quote = None);
    load_free().await;
    redraw();
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|m| match &mut m.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                m.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            load_free().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // This app presents nothing for another app's request yet.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let focus = with(|m| m.focus);
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "field:0" => with(|m| m.focus = 0),
            "field:1" => with(|m| m.focus = 1),
            "Tab" | "Down" | "Up" | "BackTab" => with(|m| m.focus = 1 - m.focus),
            "Enter" if focus == 0 => price().await,
            "Enter" => buy().await,
            "Backspace" => with(|m| {
                let focus = m.focus;
                m.fields[focus].pop();
                if focus == 0 {
                    m.quote = None;
                }
            }),
            c if c.chars().count() == 1 && !key.ctrl => with(|m| {
                let focus = m.focus;
                m.fields[focus].push_str(c);
                if focus == 0 {
                    m.quote = None;
                }
            }),
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        if mouse.kind == "down" && (mouse.y == 2 || mouse.y == 3) {
            with(|m| m.focus = (mouse.y - 2) as usize);
            redraw();
        }
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        // The client's messages only: symbol's plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
