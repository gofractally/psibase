//! Mailbox on a terminal: `mailbox`'s `/cli/cli.wasm`.
//!
//! What the NETWORK ITSELF holds of the signed-in account's mail, read by
//! the app's own plugin: its one outbox link, and the slots at it (who
//! has something waiting for it under their own link). It reads only:
//! mail is fetched, acked and cleared by Home, for every app. What is
//! shown is the chain's word. Nothing of what was written is here: the
//! chain holds no message, only "look at my link".

use mailbox_client_api::{self as api, Link, Slot};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

pub const HINT: &str = "r: read again   Esc: leave";

/// What the screen is drawn from.
#[derive(Default)]
pub struct Model {
    /// The account's own link; None: not read yet; Some(None): it has none.
    pub link: Option<Option<Link>>,
    /// The slots at the account; None: not read yet.
    pub slots: Option<Vec<Slot>>,
    /// Why it could not be read, in the plugin's words.
    pub failed: Option<String>,
}

/// A time in seconds since 1970 as a day, UTC: "2033-05-18".
pub fn day(seconds: u32) -> String {
    // (Days to a civil date: the usual arithmetic on eras of 400 years.)
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// A content id's 36 bytes, shortened for a line: its first and last bytes in hex.
pub fn short(root: &[u8]) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    if root.len() <= 12 {
        hex(root)
    } else {
        format!("{}…{}", hex(&root[..6]), hex(&root[root.len() - 4..]))
    }
}

/// The screen, as text.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = vec![
        "Mailbox: what the network itself holds of your mail".to_string(),
        String::new(),
    ];
    if let Some(why) = &m.failed {
        out.push(format!("  It could not be read: {why}"));
        return out;
    }
    out.push("Your outbox link (one for everything you send through the network; it does not say to whom):".to_string());
    match &m.link {
        None => out.push("  Reading…".to_string()),
        Some(None) => out.push(
            "  None. Nothing of yours is waiting to be found through the network.".to_string(),
        ),
        Some(Some(link)) => {
            let at = if link.at.is_empty() {
                "in the network's own Files".to_string()
            } else {
                format!("at the host {}, as you said it", link.at)
            };
            out.push(format!(
                "  {}  pinned {at}  written in block {}",
                short(&link.root),
                link.version
            ));
        }
    }
    out.push(String::new());
    out.push(
        "Waiting for you (each account here paid to leave you a notice on the network):"
            .to_string(),
    );
    match &m.slots {
        None => out.push("  Reading…".to_string()),
        Some(slots) if slots.is_empty() => out.push("  Nobody.".to_string()),
        Some(slots) => {
            out.extend(
                slots
                    .iter()
                    .map(|slot| format!("  {:<18} until {} (UTC)", slot.from, day(slot.expires))),
            );
            out.push(String::new());
            out.push("  The network records for good that each of them wrote to you. It holds no message:".to_string());
            out.push(
                "  Home fetches what is waiting, for every app, and clears the notice.".to_string(),
            );
        }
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

/// Reads the account's link and the slots at it.
async fn load() {
    let link = match plugin().link(String::new()).await {
        Ok(link) => link,
        Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
    };
    let slots = match plugin().my_slots().await {
        Ok(slots) => slots,
        Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
    };
    with(|s| {
        s.model.failed = None;
        s.model.link = Some(link);
        s.model.slots = Some(slots);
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
            "r" if !key.ctrl => {
                with(|s| s.model = Model::default());
                redraw();
                load().await;
            }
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
