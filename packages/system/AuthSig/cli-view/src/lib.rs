//! The account page on a terminal: auth-sig's `/cli/cli.wasm`.
//!
//! "Sign-in & security" as the web page has it, read-only: the account's
//! status, its two keys, its recovery partner and the two waits, and what
//! waits on the account as somebody's recovery partner. It asks its own
//! app's client plugin and nothing else; every line is of the chain as of
//! the last read (`r` reads again).
//!
//! NOTHING IS CHANGED FROM HERE. What only the owner key may sign is done
//! in the browser's "Account & keys", where the passkey is; a recovery
//! partner answers on the web page. The screen says so.
//!
//! WORDS: account, key, recovery partner. The plumbing's own (what a key
//! is checked by, a key's sequence number) are behind `d`, Details, as on
//! the page.

use auth_sig_client_api::{self as api, Status};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

/// What was read, or the words of whoever failed to read it. A failed
/// read is never shown as an empty answer.
pub type Read<T> = std::result::Result<T, String>;

/// Everything the screen shows.
pub struct Model {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// Its record; None: not read yet.
    pub status: Option<Status>,
    /// The accounts it is the recovery partner of; None: not read yet.
    pub partner_of: Option<Read<Vec<String>>>,
    /// Those that wait on it. Not asked where it is nobody's partner.
    pub waiting: Read<Vec<Status>>,
    /// Why the chain could not be read: the host's own sentence.
    pub failed: Option<String>,
    /// Whether Details are shown.
    pub details: bool,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            user: String::new(),
            status: None,
            partner_of: None,
            waiting: Ok(Vec::new()),
            failed: None,
            details: false,
        }
    }
}

pub const HINT: &str = "r: read again   d: details   Esc: leave";

/// A length of time in the words the page uses ("24 hours", "7 days").
pub fn length(seconds: u32) -> String {
    let count = |n: u32, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    if seconds >= 172_800 && seconds % 86_400 == 0 {
        count(seconds / 86_400, "day")
    } else if seconds % 3_600 == 0 {
        count(seconds / 3_600, "hour")
    } else {
        count(seconds.div_ceil(60), "minute")
    }
}

/// The chain's time as a person reads it: "2026-12-15 01:03 UTC".
pub fn when(time: &str) -> String {
    match time.split_once('T') {
        Some((day, rest)) if rest.len() >= 5 => format!("{day} {} UTC", &rest[..5]),
        _ => time.to_string(),
    }
}

/// What is pending, in a sentence about `who` ("A new owner key", "bob as recovery partner").
pub fn pending_words(s: &Status) -> Option<String> {
    let p = s.pending.as_ref()?;
    Some(match p.kind.as_str() {
        "ownerKeys" => "a new owner key".to_string(),
        "partner" if p.partner.is_empty() => "having no recovery partner".to_string(),
        "partner" => format!("@{} as recovery partner", p.partner),
        "delays" => format!(
            "new waits: {} before a change, {} to freeze after",
            length(p.pause_seconds),
            length(p.freeze_seconds)
        ),
        _ => "a change".to_string(),
    })
}

/// Said in place of an account's record where one of its keys came
/// without the 32 bytes that name its checker ([`checked_by`]).
pub const KEY_WITHOUT_CHECKER: &str = "a key came without the 32 bytes that name its checker";

/// What a key is "Checked by", as Details says it under that label:
///
/// - the account that holds the code of the key's checker now, by the
///   name the plugin gives for showing: the name alone (`verify-k1`);
/// - where it gives none, `code that no checker account holds any more`,
///   a middle dot, and the checker's 32 bytes as a person reads them: 64
///   lower-case hex digits in sixteen groups of four, ALL of them
///   (`code that no checker account holds any more · 98a7 9e4e ef21 5b72`
///   and twelve groups more). Details is where a person asks for the
///   whole of it, and the screen wraps the line: the beginning of a hash
///   never stands for the hash here.
///
/// None: the key came without the 32 bytes of a checker. Such a key is not
/// shown as a key at all ([`KEY_WITHOUT_CHECKER`]).
pub fn checked_by(key: &api::KeyInfo) -> Option<String> {
    let hash: [u8; 32] = key.checker.as_slice().try_into().ok()?;
    if !key.checker_account.is_empty() {
        return Some(key.checker_account.clone());
    }
    let groups: Vec<String> = hash
        .chunks(2)
        .map(|pair| format!("{:02x}{:02x}", pair[0], pair[1]))
        .collect();
    Some(format!(
        "code that no checker account holds any more \u{b7} {}",
        groups.join(" ")
    ))
}

/// The account's own record, as lines.
pub fn status_lines(s: &Status, details: bool) -> Vec<String> {
    if !s.found {
        return vec![format!(
            "  {} does not sign in with a key: its sign-in and security are kept somewhere else.",
            s.account
        )];
    }
    // A key that came without the 32 bytes of its checker is not shown as
    // a key at all: nothing of the record is, and the screen says so.
    let (Some(sign_in_by), Some(owner_by)) = (checked_by(&s.sign_in), checked_by(&s.owner)) else {
        return vec![format!(
            "! Your account could not be read: {KEY_WITHOUT_CHECKER}"
        )];
    };
    let partner = match s.partner.is_empty() {
        true => None,
        false => Some(format!("@{}", s.partner)),
    };
    let mut out = Vec::new();
    match s.state.as_str() {
        "normal" => out.push(
            "  Status      Protected by a passkey. Nothing needs your attention.".to_string(),
        ),
        "paused" => {
            out.push(format!("! Status      PAUSED until {}", when(&s.until)));
            match (pending_words(s), &partner) {
                (Some(what), Some(partner)) => out.push(format!("              Waiting: {what}. It takes effect then, or sooner if {partner} confirms it; {partner} can also reject it.")),
                (Some(what), None) => out.push(format!("              Waiting: {what}. It takes effect then.")),
                (None, Some(partner)) => out.push(format!("              Nothing can be done as this account until then, unless {partner} ends the pause.")),
                (None, None) => out.push("              Nothing can be done as this account until then.".to_string()),
            }
        }
        _ => {
            out.push(match s.until.is_empty() {
                true => "! Status      FROZEN".to_string(),
                false => format!("! Status      FROZEN until {}", when(&s.until)),
            });
            out.push(match &partner {
                Some(partner) => format!("              Nothing can be done as this account. Only {partner} can release it, with new keys."),
                None => "              Nothing can be done as this account, and it has no recovery partner to release it.".to_string(),
            });
        }
    }
    out.push(String::new());
    out.push(format!(
        "  Sign-in key   ends {}   signs what you do day to day",
        s.sign_in.ending
    ));
    if details {
        out.push(format!(
            "                Checked by {sign_in_by}   sequence {}",
            s.sign_in.sequence
        ));
    }
    out.push(format!(
        "  Owner key     ends {}   used only to change who controls this account",
        s.owner.ending
    ));
    if details {
        out.push(format!(
            "                Checked by {owner_by}   sequence {}",
            s.owner.sequence
        ));
    }
    out.push(String::new());
    match &partner {
        Some(partner) => out.push(format!(
            "  Recovery      {partner} can help you recover this account."
        )),
        None => {
            out.push("! Recovery      You have no recovery partner.".to_string());
            out.push(
                "                If this account is frozen, nobody can release it.".to_string(),
            );
        }
    }
    out.push(format!(
        "                A change waits {} before it takes effect.",
        length(s.pause_seconds)
    ));
    out.push(format!(
        "                After a change you can still freeze for {}.",
        length(s.freeze_seconds)
    ));
    out
}

/// One account that waits on the signed-in account as its recovery partner.
pub fn waiting_line(s: &Status) -> String {
    match (s.state.as_str(), pending_words(s)) {
        ("paused", Some(what)) => format!(
            "  @{} asks for {what}. It takes effect {} unless you answer.",
            s.account,
            when(&s.until)
        ),
        ("paused", None) => format!(
            "  @{} paused their account until {}.",
            s.account,
            when(&s.until)
        ),
        // How many sets of new keys wait was read, or it was not: what was
        // not read is claimed neither way.
        ("frozen", _) => match s.recovery_requests {
            Some(0) => format!("  @{} froze their account.", s.account),
            Some(_) => format!(
                "  @{} is frozen and asks to be let back in with new keys.",
                s.account
            ),
            None => format!("  @{} is frozen.", s.account),
        },
        _ => format!("  @{}: nothing waits any more.", s.account),
    }
}

/// The screen as lines: all of what is shown, for the drawing and for tests.
pub fn lines(m: &Model) -> Vec<String> {
    let mut out = vec![match m.user.is_empty() {
        true => "Account".to_string(),
        false => format!("Account: {}   Sign-in & security", m.user),
    }];
    out.push(String::new());
    if m.user.is_empty() {
        out.push(
            "  Nobody is signed in in this terminal. Sign in, and this shows your account."
                .to_string(),
        );
        return out;
    }
    if let Some(why) = &m.failed {
        // Not "nothing": the chain was not read.
        out.push(format!("! Your account could not be read: {why}"));
        return out;
    }
    let Some(status) = &m.status else {
        out.push("  Reading your account…".to_string());
        return out;
    };
    out.extend(status_lines(status, m.details));
    if status.found
        && (checked_by(&status.sign_in).is_none() || checked_by(&status.owner).is_none())
    {
        // Not read: nothing else is said as if it were.
        return out;
    }
    match &m.partner_of {
        // Not "you are nobody's partner": it was not read.
        Some(Err(why)) => {
            out.push(String::new());
            out.push("People you can help".to_string());
            out.push(format!(
                "! Whose recovery partner you are could not be read: {why}"
            ));
        }
        Some(Ok(accounts)) if !accounts.is_empty() => {
            out.push(String::new());
            out.push("People you can help".to_string());
            let partner_of = format!(
                "You are the recovery partner of {}.",
                accounts
                    .iter()
                    .map(|a| format!("@{a}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            match &m.waiting {
                // Not "nothing is waiting": it was not read.
                Err(why) => {
                    out.push(format!("! What waits for you could not be read: {why}"));
                    out.push(format!("  {partner_of}"));
                }
                Ok(waiting) if waiting.is_empty() => {
                    out.push(format!("  Nothing is waiting for you. {partner_of}"))
                }
                Ok(waiting) => out.extend(waiting.iter().map(waiting_line)),
            }
        }
        // Nobody's partner, or not read yet: no section.
        Some(Ok(_)) | None => {}
    }
    out.push(String::new());
    out.push(
        "  Live data from this network. Nothing is changed from here: a new key, a pause, a freeze"
            .to_string(),
    );
    out.push(
        "  and a recovery partner's answer are given on the account page in the browser."
            .to_string(),
    );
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
                _ if line.starts_with('!') => Line::styled(line, Style::new().fg(Color::Yellow)),
                _ if !line.starts_with(' ') && !line.is_empty() => {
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

async fn load() {
    let user = host::user();
    with(|s| s.model.user = user.clone());
    if user.is_empty() {
        return;
    }
    let status = match plugin().status(String::new()).await {
        Ok(status) => status,
        Err(error) => return with(|s| s.model.failed = Some(error.text().to_string())),
    };
    // Whose partner the account is: told to it alone. A terminal the chain does not answer it to says
    // so, in the words it was refused with: a failed read is not "nobody's partner", and a failed
    // read of what waits is not "nothing is waiting".
    let partner_of = plugin()
        .partner_of()
        .await
        .map_err(|e| e.text().to_string());
    let waiting = match &partner_of {
        Ok(accounts) if !accounts.is_empty() => {
            plugin().waiting().await.map_err(|e| e.text().to_string())
        }
        _ => Ok(Vec::new()),
    };
    with(|s| {
        s.model.failed = None;
        s.model.status = Some(status);
        s.model.partner_of = Some(partner_of);
        s.model.waiting = waiting;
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
            "Esc" | "q" => term::client().quit(),
            "d" => with(|s| s.model.details = !s.model.details),
            "r" => load().await,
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
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
