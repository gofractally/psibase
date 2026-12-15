//! The name market on a terminal: `namemarket`'s `/cli/cli.wasm`.
//!
//! One screen: a name, what the market says of it (free, taken, for sale
//! and at what price), and buying it. It asks its own app's plugin and
//! nothing else, and every sentence about a name or a purchase is that
//! plugin's (the page shows the same). The payment is the wallet's: the
//! plugin asks the wallet's plugin for it, and the wallet asks the person
//! in its own view where it must.

use namemarket_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

#[derive(Default)]
struct Market {
    screen: Option<Screen>,
    /// The name being typed.
    name: String,
    /// What the plugin said of the name, once asked.
    offer: Option<api::Offer>,
    /// The account that was just bought.
    bought: Option<String>,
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

const HINT: &str = "type a name, Enter: what it costs   Enter again: buy it   Esc: leave";

/// Said when the wallet has to ask the person first.
pub const APPROVE_FIRST: &str = "Approve the payment in your wallet, then press Enter here again.";

/// What the screen says before a name was asked about.
pub const ABOUT: &str =
    "A name with at least four characters and a digit is free. Every other name is sold here.";

/// THE ONE PLACE an account's name is drawn in this view: `@name`, whole,
/// in the colour kept for names. The `@` is the mark that does not depend
/// on colour. Only for a name the plugin gave as an account's.
fn account(name: &str) -> Span<'static> {
    Span::styled(
        format!("@{name}"),
        Style::new()
            .fg(Color::LightMagenta)
            .add_modifier(Modifier::BOLD),
    )
}

fn redraw() {
    with(|m| {
        let Some(mut screen) = m.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let mut lines = vec![
                Line::styled("Name Market", head),
                Line::from(""),
                Line::from(format!("  Name    {}", m.name)),
                Line::from(""),
            ];
            match &m.offer {
                None => lines.push(Line::styled(format!("  {ABOUT}"), dim)),
                Some(offer) => {
                    if offer.state != api::offer::NOT_A_NAME {
                        lines.push(Line::from(vec![Span::raw("  "), account(&offer.name)]));
                    }
                    lines.push(Line::from(format!("  {}", offer.says)));
                    if offer.state == api::offer::FOR_SALE {
                        lines.push(Line::styled("  The price moves with demand. You never pay more than the price shown. Enter buys it: the account is registered and your account owns it.", dim));
                    }
                }
            }
            lines.push(Line::from(""));
            if let Some(name) = &m.bought {
                lines.push(Line::from(vec![Span::raw("  "), account(name)]));
            }
            let colour = if m.failed { Color::LightRed } else { Color::Green };
            lines.push(Line::styled(format!("  {}", m.message), Style::new().fg(colour)));
            if area.height > 2 {
                term::hit(Rect::new(area.x, area.y + 2, area.width, 1), "field:0");
            }
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
            let x = 10 + m.name.chars().count() as u16;
            if area.height > 2 {
                frame.set_cursor_position((area.x + x, area.y + 2));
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

async fn price() {
    let name = with(|m| {
        m.bought = None;
        m.name.clone()
    });
    match plugin().offer(name).await {
        Ok(offer) => {
            with(|m| {
                m.offer = Some(offer);
                m.message.clear();
            });
            redraw();
        }
        Err(error) => {
            with(|m| m.offer = None);
            say(Err(error));
        }
    }
}

async fn buy(name: String, most: u64) {
    say(Ok("Buying…".to_string()));
    // No address to return to in a terminal: the wallet's view comes to
    // the front by itself where the person must decide.
    match plugin().buy(name, most, String::new()).await {
        Ok(done) => {
            with(|m| {
                m.offer = None;
                m.name.clear();
                m.bought = Some(done.name);
            });
            say(Ok(done.text));
        }
        Err(error) if error.kind() == pcp::kind::NEEDS_USER => {
            say(Err(pcp::Error::new(APPROVE_FIRST)))
        }
        Err(error) => say(Err(error)),
    }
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
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // This app presents nothing for another app's request.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        // What Enter means: the name's price, or, once the plugin said it
        // is for sale, the purchase at that price.
        let for_sale = with(|m| {
            m.offer
                .as_ref()
                .filter(|offer| offer.state == api::offer::FOR_SALE)
                .map(|offer| (offer.name.clone(), offer.price_units))
        });
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "Enter" => match for_sale {
                Some((name, most)) => buy(name, most).await,
                None => price().await,
            },
            "Backspace" => with(|m| {
                m.name.pop();
                m.offer = None;
            }),
            c if c.chars().count() == 1 && !key.ctrl => with(|m| {
                m.name.push_str(c);
                m.offer = None;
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
        // The client's messages only: the market's plugin emits no events to its views.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
