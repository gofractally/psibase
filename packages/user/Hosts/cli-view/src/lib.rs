//! The Hosts registry on a terminal: `hosts`'s `/cli/cli.wasm`.
//!
//! One screen: the signed-in account's own list of hosts, in its order
//! (the first is its first choice), and any host looked up by its account
//! name. Everything shown is the chain's word, read by the app's own
//! plugin through the person's own node: what a host CLAIMS (its domains,
//! its prices, its countries) and what accounts said of it (reviews, who
//! lists it). Nothing here contacts a host, and nothing is changed here:
//! the list, a review and what is paid in advance are changed on the
//! Hosts page.

use hosts_client_api::{self as api, Cap, Host};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

/// What the screen is drawn from.
#[derive(Default)]
pub struct Model {
    /// The account's own hosts, in its order; None: not read yet.
    pub mine: Option<Vec<Host>>,
    /// Why the list could not be read, in the plugin's words.
    pub failed: Option<String>,
    /// The account's cap for each of them, in the same order (None: it
    /// could not be read).
    pub caps: Vec<Option<Cap>>,
    /// Which of them is shown in full.
    pub chosen: usize,
    /// The account name being typed, and what looking it up answered.
    pub typed: String,
    pub found: Option<Host>,
    pub message: String,
}

pub const HINT: &str =
    "Up/Down: your hosts   type a host's account, Enter: look it up   Esc: leave";

/// "4.6 (12 reviews)", or that there are none.
pub fn rating(host: &Host) -> String {
    match host.reviews {
        0 => "no reviews yet".to_string(),
        1 => format!("{}.{} stars (1 review)", host.tenths / 10, host.tenths % 10),
        n => format!(
            "{}.{} stars ({n} reviews)",
            host.tenths / 10,
            host.tenths % 10
        ),
    }
}

/// One line of a list: the account, its name, its first domain, its rating.
pub fn row(host: &Host) -> String {
    let name = if host.name.is_empty() {
        "(no listing)"
    } else {
        host.name.as_str()
    };
    let domain = host.domains.first().map_or("no domain", String::as_str);
    format!("{:<18} {name}  {domain}  {}", host.account, rating(host))
}

/// Everything the registry says of one host, in plain lines. Prices are
/// in the token's smallest unit, as the chain keeps them.
pub fn detail(host: &Host) -> Vec<String> {
    let list = |words: &[String], none: &str| {
        if words.is_empty() {
            none.to_string()
        } else {
            words.join(", ")
        }
    };
    let mut lines = vec![format!(
        "{}  {}",
        host.account,
        if host.name.is_empty() {
            "(no listing)"
        } else {
            &host.name
        }
    )];
    if !host.pitch.is_empty() {
        lines.push(host.pitch.clone());
    }
    lines.push(format!(
        "Domains it claims: {}",
        list(&host.domains, "none")
    ));
    lines.push(
        if host.key.is_empty() { "It has published no key: it cannot be verified, and nothing is sent to it.".to_string() } else { "It has published the key its nodes sign with: an app verifies the node at a domain against it before sending anything.".to_string() },
    );
    lines.push(format!(
        "Offers: {}   Countries, as it says: {}",
        list(&host.services, "nothing said"),
        list(&host.countries, "none said")
    ));
    lines.push(format!(
        "Prices: {} for one GB kept thirty days, {} for one GB sent or received",
        host.storage_price, host.net_price
    ));
    lines.push(format!(
        "It lets an account run up {} before it must have paid in advance",
        host.credit_limit
    ));
    lines.push(format!(
        "{}   first choice of {} accounts, listed by {}",
        rating(host),
        host.primary,
        host.listed
    ));
    if host.producer {
        lines.push("It is one of the network's block producers now.".to_string());
    }
    lines
}

/// "2026-12" of a month kept as year * 100 + month.
pub fn month(period: u32) -> String {
    format!("{}-{:02}", period / 100, period % 100)
}

/// What the account's cap for a host says, in plain lines. Amounts are
/// in the token's smallest unit, as the chain keeps them.
pub fn cap_lines(cap: Option<&Cap>) -> Vec<String> {
    let Some(cap) = cap else {
        return vec!["Your cap for it could not be read.".to_string()];
    };
    if cap.cap == "0" && cap.lower_from == 0 {
        return vec![
            "You set no cap for it: it can draw nothing of what you pay it in advance, and counts none of it.".to_string(),
            "A cap is the most it may draw in one month. The Hosts page is where you set it.".to_string(),
        ];
    }
    let mut lines = vec![format!(
        "Your cap for it: it may draw at most {} in one month. In {} it has drawn {}.",
        cap.cap,
        month(cap.month),
        cap.drawn
    )];
    if cap.lower_from != 0 {
        lines.push(if cap.lower == "0" {
            format!(
                "From {} it may draw nothing: you took the cap away.",
                month(cap.lower_from)
            )
        } else {
            format!(
                "From {} the cap is {}: a lower cap holds from the next month.",
                month(cap.lower_from),
                cap.lower
            )
        });
    }
    lines
}

/// The screen, as text.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = vec![
        "Hosts".to_string(),
        String::new(),
        "Your hosts, in your order (the first is your first choice):".to_string(),
    ];
    match (&m.failed, &m.mine) {
        (Some(why), _) => out.push(format!("  They could not be read: {why}")),
        (None, None) => out.push("  Reading…".to_string()),
        (None, Some(mine)) if mine.is_empty() => out
            .push("  You list no hosts yet. The Hosts page is where you choose them.".to_string()),
        (None, Some(mine)) => {
            for (i, host) in mine.iter().enumerate() {
                out.push(format!(
                    "{} {}",
                    if i == m.chosen { ">" } else { " " },
                    row(host)
                ));
            }
            out.push("  This list is published: signed-in accounts are told it. One who writes to you while you".to_string());
            out.push(
                "  are offline tries these hosts in this order, and the network itself after them."
                    .to_string(),
            );
            if let Some(host) = mine.get(m.chosen) {
                out.push(String::new());
                out.extend(detail(host).into_iter().map(|line| format!("  {line}")));
                // (Only of a registered host: one that left has nothing to draw with.)
                if !host.storage_price.is_empty()
                    || !host.key.is_empty()
                    || !host.domains.is_empty()
                {
                    out.extend(
                        cap_lines(m.caps.get(m.chosen).and_then(Option::as_ref))
                            .into_iter()
                            .map(|line| format!("  {line}")),
                    );
                }
            }
        }
    }
    out.push(String::new());
    out.push(format!("Look up a host: {}", m.typed));
    if !m.message.is_empty() {
        out.push(format!("  {}", m.message));
    }
    if let Some(host) = &m.found {
        out.extend(detail(host).into_iter().map(|line| format!("  {line}")));
    }
    out
}

struct State {
    screen: Option<Screen>,
    model: Model,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { screen: None, model: Model::default() });
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn redraw() {
    with(|s| {
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let text: Vec<Line> = lines(&s.model)
            .into_iter()
            .enumerate()
            .map(|(i, line)| match i {
                0 => Line::styled(
                    line,
                    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                ),
                _ if line.starts_with('>') => {
                    Line::styled(line, Style::new().add_modifier(Modifier::BOLD))
                }
                _ => Line::from(line),
            })
            .collect();
        screen.draw(|frame| {
            frame.render_widget(
                Paragraph::new(text).wrap(Wrap { trim: false }),
                frame.area(),
            )
        });
        s.screen = Some(screen);
    });
}

/// Reads the account's list, then each host of it.
async fn load() {
    let names = match plugin().hosts_of(String::new()).await {
        Ok(names) => names,
        Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
    };
    let mut mine = Vec::new();
    let mut caps = Vec::new();
    for name in names {
        caps.push(plugin().my_cap(name.clone()).await.ok());
        match plugin().host(name.clone()).await {
            Ok(Some(host)) => mine.push(host),
            // In the list and no longer a registered host: said, not left out.
            Ok(None) => mine.push(Host {
                account: name,
                pitch: "This account is no longer a registered host.".into(),
                ..Host::default()
            }),
            Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
        }
    }
    with(|s| {
        s.model.failed = None;
        s.model.mine = Some(mine);
        s.model.caps = caps;
    });
}

async fn look_up() {
    let name = with(|s| s.model.typed.trim().to_string());
    if name.is_empty() {
        return;
    }
    let (found, message) = match plugin().host(name.clone()).await {
        Ok(Some(host)) => (Some(host), String::new()),
        Ok(None) => (None, format!("{name} is not a registered host.")),
        Err(error) => (None, error.text().to_string()),
    };
    with(|s| {
        s.model.found = found;
        s.model.message = message;
    });
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|s| match &mut s.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                s.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            load().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "Up" => with(|s| s.model.chosen = s.model.chosen.saturating_sub(1)),
            "Down" => with(|s| {
                s.model.chosen = (s.model.chosen + 1).min(
                    s.model
                        .mine
                        .as_ref()
                        .map_or(0, |m| m.len().saturating_sub(1)),
                )
            }),
            "Enter" => look_up().await,
            "Backspace" => with(|s| {
                s.model.typed.pop();
            }),
            c if c.chars().count() == 1 && !key.ctrl => with(|s| s.model.typed.push_str(c)),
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
        // The client's messages only: the plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
