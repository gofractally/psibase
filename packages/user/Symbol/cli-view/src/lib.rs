//! The symbol market on a terminal: `symbol`'s `/cli/cli.wasm`.
//!
//! One screen: a name, what it costs now, and buying it for a token the
//! user issued (or to keep for later). It asks its own app's plugin and
//! nothing else, and every sentence about a name or a purchase is that
//! plugin's (the page shows the same). The payment is the wallet's: the
//! plugin asks the wallet's plugin for it, and the wallet asks the person
//! in its own view where it must.
//!
//! Below it, the user's symbols that are on no token, a page at a time,
//! in the ORDER THE SYMBOL SERVICE KEEPS THEM: what the user owns first,
//! then what they were offered, each by the symbol's number (the number
//! the chain keeps a name as: its order need not be the alphabet's).
//! Nothing is sorted here: a sorted page would look like a sorted list
//! and is not one. If they cannot be listed the screen says
//! so, in the service's own sentence; it never shows that as "none".

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, PageInfo, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;
use symbol_client_api as api;

#[derive(Default)]
struct Market {
    screen: Option<Screen>,
    /// The name, and the number of the token to put it on.
    fields: [String; 2],
    focus: usize,
    quote: Option<api::Offer>,
    /// The user's symbols that are on no token: the page on screen, in
    /// the service's order.
    free: Vec<api::FreeSymbol>,
    /// Whether that page has one after it and one before it, and where
    /// it begins and ends.
    free_page: PageInfo,
    /// Why they could not be listed, in the words the plugin gave (the
    /// symbol service's own, where it refused).
    free_failed: Option<String>,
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

/// How many of the user's free symbols one page of this screen shows.
pub const FREE_PAGE: u32 = 20;

const HINT: &str = "type a name, Enter: its price   Tab: the token   Enter there: buy   Esc: leave";

/// Said when the wallet has to ask the person first.
pub const APPROVE_FIRST: &str = "Approve the payment in your wallet, then press Enter here again.";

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
                Line::styled("Symbols", head),
                Line::from(""),
                Line::from(format!("  Name    {}", m.fields[0])),
                Line::from(format!("  Token   {}", m.fields[1])),
                Line::from(""),
            ];
            match &m.quote {
                None => lines.push(Line::styled("  A symbol is a short name for a token: 3 to 7 letters.", dim)),
                Some(offer) => {
                    lines.push(Line::from(format!("  {}", offer.says)));
                    if offer.state == api::offer::FOR_SALE {
                        lines.push(Line::styled("  The price moves with demand. Token: the number of a token you created (your wallet shows it), or empty to keep the symbol for later. Enter there buys.", dim));
                    }
                }
            }
            lines.push(Line::from(""));
            if let Some(why) = &m.free_failed {
                // Not "none": the list is not known.
                lines.push(Line::styled(format!("  Your symbols on no token could not be listed: {why}"), Style::new().fg(Color::LightRed)));
            } else if !m.free.is_empty() {
                let names: Vec<String> = m
                    .free
                    .iter()
                    .map(|s| if s.offered { format!("{} (offered)", s.symbol.to_uppercase()) } else { s.symbol.to_uppercase() })
                    .collect();
                lines.push(Line::styled(format!("  Yours, on no token: {}", names.join(", ")), dim));
                // Where a user would wonder: with more than one, why
                // these and why in this order.
                if m.free.len() > 1 || m.free_page.has_next_page || m.free_page.has_previous_page {
                    let mut order = "  In the symbol service's order: what you own first, then what you were offered.".to_string();
                    match (m.free_page.has_previous_page, m.free_page.has_next_page) {
                        (false, false) => {}
                        (false, true) => order.push_str(&format!(" The first {}: PageDown shows more.", m.free.len())),
                        (true, true) => order.push_str(" A page of them: PageDown shows more, PageUp the ones before."),
                        (true, false) => order.push_str(" The last of them: PageUp shows the ones before."),
                    }
                    lines.push(Line::styled(order, dim));
                }
            }
            let colour = if m.failed { Color::LightRed } else { Color::Green };
            lines.push(Line::styled(format!("  {}", m.message), Style::new().fg(colour)));
            // The two fields can be pointed at (lines 2 and 3): `field:N`.
            for field in 0..2u16 {
                if 2 + field < area.height {
                    term::hit(Rect::new(area.x, area.y + 2 + field, area.width, 1), format!("field:{field}"));
                }
            }
            // The lines above the list are short; the list and a failure
            // are as long as they are, and are shown whole.
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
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

/// Reads a page of the user's free symbols. A failure is kept and shown
/// (the service's sentence, e.g. on a chain whose symbol service does not
/// keep who holds which symbol): the names of an earlier answer are not
/// left on the screen as if they were the answer.
async fn load_free(page: Page) {
    match plugin().free_symbols(page).await {
        Ok(page) => with(|m| {
            m.free_failed = None;
            m.free_page = page.page_info;
            m.free = page.edges.into_iter().map(|e| e.node).collect();
        }),
        Err(error) => with(|m| {
            m.free_failed = Some(error.text().to_string());
            m.free_page = PageInfo::default();
            m.free.clear();
        }),
    }
}

/// The page after the one on screen (`forward`), or the one before it.
async fn turn_free(forward: bool) {
    let page = with(|m| match forward {
        true if m.free_page.has_next_page => {
            Some(Page::after(FREE_PAGE, m.free_page.end_cursor.clone()))
        }
        false if m.free_page.has_previous_page => {
            Some(Page::before(FREE_PAGE, m.free_page.start_cursor.clone()))
        }
        _ => None,
    });
    if let Some(page) = page {
        load_free(page).await;
    }
}

async fn price() {
    let name = with(|m| m.fields[0].clone());
    match plugin().offer(name).await {
        Ok(offer) => {
            with(|m| {
                if offer.state == api::offer::FOR_SALE {
                    m.focus = 1;
                }
                m.quote = Some(offer);
                m.message.clear();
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
    let (name, token, most) = with(|m| {
        (
            m.fields[0].clone(),
            m.fields[1].clone(),
            m.quote
                .as_ref()
                .filter(|q| q.state == api::offer::FOR_SALE)
                .map(|q| q.price_units.clone()),
        )
    });
    let Some(most) = most else {
        return say(Err(pcp::Error::new("Enter on the name first: its price")));
    };
    // No token named: the symbol is kept for later.
    let token = match token.trim() {
        "" => 0,
        text => match text.parse::<u32>() {
            Ok(token) if token != 0 => token,
            _ => {
                return say(Err(pcp::Error::new(
                    "Token: the number of a token you created, or empty",
                )))
            }
        },
    };
    say(Ok("Buying…".to_string()));
    // No address to return to in a terminal: the wallet's view comes to
    // the front by itself where the person must decide.
    match plugin().buy(token, name, most, String::new()).await {
        Ok(done) => {
            say(Ok(done.text));
            with(|m| m.quote = None);
        }
        Err(error) if error.kind() == pcp::kind::NEEDS_USER => {
            say(Err(pcp::Error::new(APPROVE_FIRST)))
        }
        Err(error) => say(Err(error)),
    }
    load_free(Page::first(FREE_PAGE)).await;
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
            load_free(Page::first(FREE_PAGE)).await;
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
            "PageDown" => turn_free(true).await,
            "PageUp" => turn_free(false).await,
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
