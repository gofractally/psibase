//! The invite app on a terminal: `invite`'s `/cli/cli.wasm`.
//!
//! A GIFT INVITE is a link that makes one new account, which starts with
//! fuel and a welcome gift its inviter paid for. (Where the network keeps
//! favors, the inviter's good will is put on record as one when the
//! account is made. Whether it does is the network's, and this view is not
//! told before an invite is used: it promises none, and says of a used
//! invite only that one is on record where the invite's record holds one.)
//! Three screens:
//! the invites the signed-in account made (the newest first), one of them
//! in full, and making one. It asks its own app's plugin and nothing else,
//! and what a command answered is shown in that plugin's sentence.
//!
//! What is made here, as on the page, is the invite's key and its link
//! (make.rs). The link's secret goes to the plugin, which keeps it on this
//! device so that the link can be shown again, and to the screen; nowhere
//! else. The payment is the wallet's: the plugin asks the wallet's plugin
//! for it. A text screen is not shown another app's approval, so where the
//! wallet has to ask the person first the screen says so, in the wallet's
//! words, and what to do: decide it in the Wallet, then ask here again
//! (the same invite is asked for, not a second one).

pub mod make;

use invite_client_api as api;
use make::Made;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The invites the account made.
    #[default]
    List,
    /// One of them, by its id.
    One(u32),
    /// Making one: the fuel and the gift are typed.
    New,
}

/// What Enter on the third screen was about, kept while the person decides
/// in the wallet: asked again, it is the same invite.
struct Draft {
    made: Made,
    fuel: String,
    gift: String,
}

/// The invite this screen just made: its link is shown from here even if
/// the list could not be read again.
struct Fresh {
    id: u32,
    secret: String,
    gives: String,
}

#[derive(Default)]
struct Ui {
    screen: Option<Screen>,
    mode: Mode,
    /// The network, as the client names it: for the link.
    network: String,
    /// The plugin answered once: an empty list is "none", not "not known".
    loaded: bool,
    quote: Option<api::Quote>,
    invites: Vec<api::Invite>,
    selected: usize,
    /// The fuel and the gift, as typed.
    fields: [String; 2],
    focus: usize,
    draft: Option<Draft>,
    fresh: Option<Fresh>,
    /// The invite whose cancelling waits for `y`.
    confirm: Option<u32>,
    busy: bool,
    hint: &'static str,
    message: String,
    failed: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

/// A command: it ends when the chain (and, for a payment, the wallet) answered.
fn command() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

const HINT_LIST: &str =
    "Enter: show   n: new   c: cancel   t: take back   r: read again   Esc: leave";
const HINT_ONE: &str = "c: cancel   t: take back   Esc: back to the list";
const HINT_NEW: &str =
    "type the amounts   Tab: the other one   Enter: make the invite   Esc: the list";

/// Said after the wallet's own sentence, where the wallet has to ask the person first.
pub const DECIDE_IN_WALLET: &str = "Open the Wallet, decide it there under its waiting requests, then press Enter here again: the same invite is asked for.";

/// Said under a link.
pub const LINK_NOTE: &str = "Whoever opens this link can make the account: give it to one person.";

// ---------------------------------------------------------------- words

/// A decimal a person typed, in the token's smallest unit; None if it is not an amount of this token.
pub fn units(text: &str, precision: u8) -> Option<u128> {
    let text = text.trim();
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (whole.is_empty() && part.is_empty())
        || !digits(whole)
        || !digits(part)
        || part.len() > precision as usize
        || whole.len() > 20
    {
        return None;
    }
    format!("{whole}{part:0<width$}", width = precision as usize)
        .parse()
        .ok()
}

/// Units as a decimal without the places that say nothing: "12.5", "3".
pub fn decimal(units: u128, precision: u8) -> String {
    let digits = format!("{units:0>width$}", width = precision as usize + 1);
    let (whole, part) = digits.split_at(digits.len() - precision as usize);
    let part = part.trim_end_matches('0');
    if part.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{part}")
    }
}

/// Seconds since 1970 as a day and a time, in UTC (a view has no time zone): "2026-12-17 14:05 UTC".
pub fn when(seconds: u32) -> String {
    let (days, rest) = (seconds as i64 / 86400, seconds % 86400);
    // The civil date of a day's number (days since 1970-01-01).
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// The invite service's own address on the network the client named (the
/// node's host): what a link begins with. A name under `localhost` is a
/// development chain, reached without TLS.
pub fn origin(network: &str) -> String {
    let host = match network.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => network,
    };
    let scheme = if host == "localhost" || host.ends_with(".localhost") {
        "http"
    } else {
        "https"
    };
    format!("{scheme}://invite.{network}")
}

/// The link of an invite, whole. Where the client did not say what the
/// network is called, the part that is known.
fn link(network: &str, id: u32, secret: &str) -> String {
    match network.is_empty() {
        true => make::link_of("(the invite app's address)", id, secret),
        false => make::link_of(&origin(network), id, secret),
    }
}

fn gives_of(fuel: &str, gift: &str, label: &str) -> String {
    let part = |amount: &str, what: &str| {
        if amount == "0" || amount.is_empty() {
            None
        } else {
            Some(format!("{amount} {label} {what}"))
        }
    };
    [part(fuel, "fuel"), part(gift, "gift")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What became of an invite, as the page says it.
fn about(invite: &api::Invite) -> String {
    match invite.state.as_str() {
        // (A favor is said only where one came of the invite: the plugin
        // hands on nothing where the record holds none, which is a host's
        // sign-up and every invite of a network with no `favor` service.
        // Where one did, ITS AMOUNT IS NOT SAID: what the plugin hands on
        // is the record's bare steps, which is not what a person reads,
        // and no rule of this view's own is put to it. Wording the amount
        // is owed to Favor's own plugin.)
        "used" if invite.favor.is_empty() => format!("Made @{}.", invite.account),
        "used" => format!("Made @{}. A favor is on record.", invite.account),
        "open" => "Open: nobody has used it yet.".to_string(),
        _ if invite.reclaimable => {
            "Ran out unused. Its fuel and gift can be taken back.".to_string()
        }
        "expired" => "Ran out unused. Its fuel and gift were taken back.".to_string(),
        _ => "Cancelled. Its fuel and gift went back to your invite deposit.".to_string(),
    }
}

/// The sums of the third screen, from what is typed and the quote: the
/// lines to show, and why an invite cannot be made of them (empty: it can).
fn sums(quote: &api::Quote, fuel: &str, gift: &str) -> (Vec<String>, String) {
    if !quote.available {
        return (
            Vec::new(),
            "This network has no token for fuel yet, so there is nothing an invite could give."
                .to_string(),
        );
    }
    let (label, precision) = (&quote.label, quote.precision);
    let mut lines = vec![format!("  The network takes    {} {label} for the transaction that will make the account (never given back).", quote.cost)];
    let (Some(f), Some(g)) = (units(fuel, precision), units(gift, precision)) else {
        return (
            lines,
            format!("An amount is digits, with at most {precision} decimal places."),
        );
    };
    let (cost, deposit) = (
        quote.cost_units.parse::<u128>().unwrap_or(0),
        quote.deposit_units.parse::<u128>().unwrap_or(0),
    );
    let total = f + g + cost;
    let from_deposit = deposit.min(total);
    // What they are given: the fuel and the gift. NOTHING IS PROMISED OF A
    // FAVOR: one is recorded only on a network that keeps favors, which
    // this view is not told, and the base system has no such service.
    lines.push(format!(
        "  They are given       {} {label}: the fuel and the gift.",
        decimal(f + g, precision)
    ));
    lines.push(format!(
        "  Your invite deposit  {} {label}{}",
        quote.deposit,
        if deposit == 0 {
            ""
        } else {
            ": what invites you cancelled or took back returned. It is used first."
        }
    ));
    lines.push(format!(
        "  Total                {} {label}: {}",
        decimal(total, precision),
        if from_deposit == 0 {
            "from your wallet, in one approval.".to_string()
        } else if from_deposit == total {
            "from your invite deposit.".to_string()
        } else {
            format!(
                "{} {label} from your invite deposit, {} {label} from your wallet.",
                decimal(from_deposit, precision),
                decimal(total - from_deposit, precision)
            )
        }
    ));
    (
        lines,
        if f == 0 && g == 0 {
            "An invite gives fuel, a gift, or both.".to_string()
        } else {
            String::new()
        },
    )
}

// -------------------------------------------------------------- drawing

/// How many lines stand above the first row of the list.
const LIST_TOP: u16 = 5;
/// How many lines below the rows are kept for what was said.
const SAID_ROOM: u16 = 5;

fn redraw() {
    with(|ui| {
        let hint = match ui.mode {
            Mode::List => HINT_LIST,
            Mode::One(_) => HINT_ONE,
            Mode::New => HINT_NEW,
        };
        if ui.screen.is_some() && ui.hint != hint {
            ui.hint = hint;
            term::client().hint(hint.to_string());
        }
        let Some(mut screen) = ui.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let area = frame.area();
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let bad = Style::new().fg(Color::LightRed);
            let said = Line::styled(format!("  {}", ui.message), Style::new().fg(if ui.failed { Color::LightRed } else { Color::Green }));
            let mut lines = Vec::new();
            let mut cursor = None;
            match ui.mode {
                Mode::List => {
                    lines.push(Line::styled("Invites", head));
                    lines.push(Line::from(""));
                    lines.push(match &ui.quote {
                        Some(quote) if quote.available => Line::styled(
                            format!("  An invite takes its fuel, its gift and {} {} for the network. Your invite deposit holds {} {}.", quote.cost, quote.label, quote.deposit, quote.label),
                            dim,
                        ),
                        Some(_) => Line::styled("  This network has no token for fuel yet, so there is nothing an invite could give.", dim),
                        None => Line::styled("  A link that makes one new account, with fuel and a welcome gift from you.", dim),
                    });
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {:<9} {:<10} {:<14} {:<14} {:<19} {}", "Invite", "State", "Fuel", "Gift", "Made", "Good until"), dim));
                    // As many rows as fit, the chosen one among them.
                    let room = area.height.saturating_sub(LIST_TOP + SAID_ROOM).max(1) as usize;
                    let first = (ui.selected + 1).saturating_sub(room);
                    for (row, invite) in ui.invites.iter().enumerate().skip(first).take(room) {
                        let amount = |amount: &str| format!("{amount} {}", invite.label);
                        let text = format!(
                            "{} {:<9} {:<10} {:<14} {:<14} {:<19} {}{}{}",
                            if row == ui.selected { ">" } else { " " },
                            invite.address,
                            invite.state,
                            amount(&invite.fuel),
                            amount(&invite.gift),
                            if invite.account.is_empty() { "-".to_string() } else { format!("@{}", invite.account) },
                            &when(invite.expires)[..10],
                            if invite.reclaimable { "  can be taken back" } else { "" },
                            // (Who it is for: the inviter's own note, kept on this device by the plugin.)
                            if invite.whom.is_empty() { String::new() } else { format!("  for {}", invite.whom) },
                        );
                        let y = LIST_TOP + (row - first) as u16;
                        if y < area.height {
                            term::hit(Rect::new(area.x, area.y + y, area.width, 1), format!("row:{row}"));
                        }
                        lines.push(if row == ui.selected { Line::styled(text, Style::new().add_modifier(Modifier::BOLD)) } else { Line::from(text) });
                    }
                    if ui.invites.is_empty() && ui.loaded {
                        lines.push(Line::from("  No invites yet. n makes one."));
                    }
                    // A row is one line (a long one is cut, and the second
                    // screen shows it whole); what was said is shown whole,
                    // below the rows.
                    let rows = (lines.len() as u16 + 1).min(area.height);
                    frame.render_widget(Paragraph::new(lines), Rect::new(area.x, area.y, area.width, rows));
                    frame.render_widget(Paragraph::new(said).wrap(Wrap { trim: false }), Rect::new(area.x, area.y + rows, area.width, area.height - rows));
                }
                Mode::One(id) => {
                    let invite = ui.invites.iter().find(|i| i.id == id);
                    let fresh = ui.fresh.as_ref().filter(|f| f.id == id);
                    lines.push(Line::styled(format!("Invite {}", make::address(id)), head));
                    lines.push(Line::from(""));
                    let secret = match (invite, fresh) {
                        (Some(invite), _) if !invite.secret.is_empty() => invite.secret.clone(),
                        (Some(invite), Some(fresh)) if invite.state == "open" => fresh.secret.clone(),
                        (None, Some(fresh)) => fresh.secret.clone(),
                        _ => String::new(),
                    };
                    match (invite, fresh) {
                        (Some(invite), _) => {
                            lines.push(Line::from(format!("  State        {}", invite.state)));
                            lines.push(Line::from(format!("  Fuel         {} {}", invite.fuel, invite.label)));
                            lines.push(Line::from(format!("  Gift         {} {}", invite.gift, invite.label)));
                            if !invite.whom.is_empty() {
                                lines.push(Line::from(format!("  For          {}   (your note, kept on this device)", invite.whom)));
                            }
                            lines.push(Line::from(format!("  Made         {}", if invite.account.is_empty() { "nobody yet".to_string() } else { format!("@{}", invite.account) })));
                            if invite.in_contacts {
                                lines.push(Line::from(format!("  Contacts     @{} is one of your contacts", invite.account)));
                            }
                            lines.push(Line::from(format!("  {:<12} {}", if invite.state == "open" { "Runs out" } else { "Ran out" }, when(invite.expires))));
                            lines.push(Line::from(format!("  Take back    {}", if invite.reclaimable { "yes: t takes its fuel and gift back" } else { "nothing to take back" })));
                            lines.push(Line::from(""));
                            lines.push(Line::from(format!("  {}", about(invite))));
                            if invite.state == "open" && secret.is_empty() {
                                lines.push(Line::styled("  Its link was made on another device, so it cannot be shown here. c cancels it.", dim));
                            }
                        }
                        (None, Some(fresh)) => {
                            lines.push(Line::from("  State        open"));
                            lines.push(Line::from(format!("  Gives        {}", fresh.gives)));
                            lines.push(Line::from("  Good for 7 days."));
                        }
                        (None, None) => lines.push(Line::styled("  There is no such invite any more.", bad)),
                    }
                    if !secret.is_empty() {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Link", dim));
                        lines.push(Line::styled(format!("  {}", link(&ui.network, id, &secret)), Style::new().add_modifier(Modifier::BOLD)));
                        lines.push(Line::styled(format!("  {LINK_NOTE} Cancelling returns its fuel and gift to your invite deposit."), dim));
                    }
                    lines.push(Line::from(""));
                    lines.push(said);
                    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
                }
                Mode::New => {
                    let label = ui.quote.as_ref().map(|q| q.label.clone()).unwrap_or_default();
                    let names = [format!("  Fuel ({label})   "), format!("  Gift ({label})   ")];
                    lines.push(Line::styled("New invite", head));
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!("{}{}", names[0], ui.fields[0])));
                    lines.push(Line::from(format!("{}{}", names[1], ui.fields[1])));
                    lines.push(Line::from(""));
                    let problem = match &ui.quote {
                        Some(quote) => {
                            let (shown, problem) = sums(quote, &ui.fields[0], &ui.fields[1]);
                            lines.extend(shown.into_iter().map(Line::from));
                            problem
                        }
                        None => "What an invite takes is not known yet: r on the list reads it again.".to_string(),
                    };
                    lines.push(Line::from(""));
                    lines.push(Line::styled("  Fuel is what the new account's first actions are paid with; the gift is theirs to keep.", dim));
                    if !problem.is_empty() {
                        lines.push(Line::styled(format!("  {problem}"), dim));
                    }
                    lines.push(said);
                    for field in 0..2u16 {
                        if 2 + field < area.height {
                            term::hit(Rect::new(area.x, area.y + 2 + field, area.width, 1), format!("field:{field}"));
                        }
                    }
                    cursor = Some(((names[ui.focus].chars().count() + ui.fields[ui.focus].chars().count()) as u16, 2 + ui.focus as u16));
                    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
                }
            }
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x.min(area.width.saturating_sub(1)), area.y + y));
                }
            }
        });
        ui.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|ui| match result {
        Ok(text) => {
            ui.message = text;
            ui.failed = false;
        }
        Err(error) => {
            ui.message = error.text().to_string();
            ui.failed = true;
        }
    });
    redraw();
}

// ------------------------------------------------------------- the plugin

/// Reads what an invite takes and the invites the account made. A failure
/// is said (and returned): what was read before stays, under the sentence.
async fn load() -> Result<()> {
    let quote = plugin().quote().await;
    let invites = match &quote {
        Ok(_) => plugin().invites().await,
        Err(error) => Err(error.clone()),
    };
    let result = match (quote, invites) {
        (Ok(quote), Ok(invites)) => with(|ui| {
            // The chosen invite stays chosen where it is still there.
            let chosen = ui.invites.get(ui.selected).map(|i| i.id);
            ui.selected = chosen
                .and_then(|id| invites.iter().position(|i| i.id == id))
                .unwrap_or(0);
            (ui.quote, ui.invites, ui.loaded) = (Some(quote), invites, true);
            Ok(())
        }),
        (Err(error), _) | (_, Err(error)) => Err(error),
    };
    if let Err(error) = &result {
        say(Err(error.clone()));
    }
    result
}

/// Enter on the third screen: one invite, asked of the plugin once.
async fn create() {
    let (fuel, gift, problem) = with(|ui| {
        let (fuel, gift) = (
            ui.fields[0].trim().to_string(),
            ui.fields[1].trim().to_string(),
        );
        let problem = match &ui.quote {
            Some(quote) => sums(quote, &fuel, &gift).1,
            None => "What an invite takes is not known yet.".to_string(),
        };
        (fuel, gift, problem)
    });
    if !problem.is_empty() {
        return say(Err(pcp::Error::new(problem)));
    }
    // The same amounts as when the wallet had to ask first: the same invite.
    let kept = with(|ui| {
        ui.draft
            .as_ref()
            .filter(|d| d.fuel == fuel && d.gift == gift)
            .map(|d| d.made.clone())
    });
    let made = match kept {
        Some(made) => made,
        None => match make::make() {
            Ok(made) => made,
            Err(why) => return say(Err(pcp::Error::new(why))),
        },
    };
    with(|ui| {
        ui.draft = Some(Draft {
            made: made.clone(),
            fuel: fuel.clone(),
            gift: gift.clone(),
        })
    });
    say(Ok("Making the invite…".to_string()));
    // No address to return to in a terminal.
    match command()
        .create(
            made.id,
            made.fingerprint.clone(),
            made.sealed.clone(),
            made.secret.clone(),
            fuel.clone(),
            gift.clone(),
            String::new(),
            String::new(),
        )
        .await
    {
        Ok(done) => {
            with(|ui| {
                let label = ui
                    .quote
                    .as_ref()
                    .map(|q| q.label.clone())
                    .unwrap_or_default();
                ui.fresh = Some(Fresh {
                    id: made.id,
                    secret: made.secret.clone(),
                    gives: gives_of(&fuel, &gift, &label),
                });
                ui.draft = None;
                ui.mode = Mode::One(made.id);
            });
            if load().await.is_ok() {
                with(|ui| {
                    ui.selected = ui.invites.iter().position(|i| i.id == made.id).unwrap_or(0)
                });
                say(Ok(done.text));
            }
        }
        Err(error) if error.kind() == pcp::kind::NEEDS_USER => {
            // The wallet's sentence, without the request's id (the wallet's business).
            let sentence = match error.needed() {
                Some(_) => error
                    .text()
                    .split_once(": ")
                    .map_or("", |(_, sentence)| sentence),
                None => error.text(),
            };
            say(Err(pcp::Error::new(format!(
                "Your wallet has to ask you first: {}. {DECIDE_IN_WALLET}",
                sentence.trim_end_matches('.')
            ))));
        }
        Err(error) => {
            // Refused: another press is another invite.
            with(|ui| ui.draft = None);
            say(Err(error));
        }
    }
}

/// Cancels the open invite `id`, or takes back what the run-out invite `id` held.
async fn take(id: u32, cancel: bool) {
    say(Ok(if cancel {
        "Cancelling…"
    } else {
        "Taking it back…"
    }
    .to_string()));
    let done = match cancel {
        true => command().cancel(id).await,
        false => command().reclaim(id).await,
    };
    match done {
        Ok(done) => {
            with(|ui| {
                if ui.fresh.as_ref().is_some_and(|f| f.id == id) {
                    ui.fresh = None;
                }
            });
            if load().await.is_ok() {
                say(Ok(done.text));
            }
        }
        Err(error) => say(Err(error)),
    }
}

/// The invite a key of the list or of the second screen is about.
fn chosen() -> Option<api::Invite> {
    with(|ui| match ui.mode {
        Mode::List => ui.invites.get(ui.selected).cloned(),
        Mode::One(id) => ui.invites.iter().find(|i| i.id == id).cloned(),
        Mode::New => None,
    })
}

/// `c`: cancelling is asked once more (its link stops working for whoever was given it).
fn ask_cancel() {
    match chosen() {
        Some(invite) if invite.state == "open" => {
            with(|ui| ui.confirm = Some(invite.id));
            say(Ok(format!("Cancel invite {}? Its link stops working, and its fuel and gift go back to your invite deposit. y: yes", invite.address)));
        }
        Some(_) => say(Err(pcp::Error::new(
            "Only an open invite can be cancelled.",
        ))),
        None => {}
    }
}

async fn take_back() {
    match chosen() {
        Some(invite) if invite.reclaimable => take(invite.id, false).await,
        Some(invite) if invite.state == "open" => say(Err(pcp::Error::new(
            "This invite has not run out yet. c cancels it, which takes it back now.",
        ))),
        Some(_) => say(Err(pcp::Error::new(
            "This invite holds nothing to take back.",
        ))),
        None => {}
    }
}

fn to(mode: Mode) {
    with(|ui| {
        ui.mode = mode;
        ui.message.clear();
        ui.failed = false;
    });
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|ui| match &mut ui.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                ui.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            // What the network is called, for a link: the client's to say.
            if let Ok(identity) = term::ask_client().identity().await {
                with(|ui| ui.network = identity.network);
            }
            let _ = load().await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // This app presents nothing for another app's request.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let (mode, busy, confirm) = with(|ui| (ui.mode, ui.busy, ui.confirm.take()));
        // One command at a time: what is typed meanwhile is not a second one.
        if busy {
            return Ok(());
        }
        with(|ui| ui.busy = true);
        let code = key.code.as_str();
        match mode {
            Mode::List | Mode::One(_) => match code {
                "y" | "Y" if confirm.is_some() => take(confirm.unwrap_or_default(), true).await,
                "c" => ask_cancel(),
                "t" => take_back().await,
                "Esc" | "Left" | "Backspace" if mode != Mode::List => to(Mode::List),
                "Esc" => term::client().quit(),
                "Up" if mode == Mode::List => {
                    with(|ui| ui.selected = ui.selected.saturating_sub(1))
                }
                "Down" if mode == Mode::List => with(|ui| {
                    ui.selected = (ui.selected + 1).min(ui.invites.len().saturating_sub(1))
                }),
                "Enter" if mode == Mode::List => {
                    if let Some(invite) = chosen() {
                        to(Mode::One(invite.id));
                    }
                }
                "n" if mode == Mode::List => {
                    to(Mode::New);
                    with(|ui| ui.focus = 0);
                }
                "r" => {
                    if load().await.is_ok() {
                        say(Ok(String::new()));
                    }
                }
                // A press on a row chooses it; on the chosen row, shows it.
                row if mode == Mode::List && row.starts_with("row:") => {
                    let row = row[4..].parse::<usize>().unwrap_or(0);
                    let again = with(|ui| {
                        std::mem::replace(
                            &mut ui.selected,
                            row.min(ui.invites.len().saturating_sub(1)),
                        ) == row
                    });
                    if let (true, Some(invite)) = (again, chosen()) {
                        to(Mode::One(invite.id));
                    }
                }
                _ if confirm.is_some() => say(Ok("Not cancelled.".to_string())),
                _ => {}
            },
            Mode::New => match code {
                "Esc" => to(Mode::List),
                "field:0" => with(|ui| ui.focus = 0),
                "field:1" => with(|ui| ui.focus = 1),
                "Tab" | "Down" | "Up" | "BackTab" => with(|ui| ui.focus = 1 - ui.focus),
                "Enter" => create().await,
                "Backspace" => with(|ui| {
                    let focus = ui.focus;
                    ui.fields[focus].pop();
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|ui| {
                    let focus = ui.focus;
                    ui.fields[focus].push_str(c);
                }),
                _ => {}
            },
        }
        with(|ui| ui.busy = false);
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        // What can be pointed at is declared while drawing: a press there arrives as a key.
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        // The client's messages only: invite's plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_favor_is_said_of_a_used_invite_only_where_one_came_of_it() {
        let used = |favor: &str| api::Invite {
            state: "used".into(),
            account: "bob".into(),
            favor: favor.into(),
            ..api::Invite::default()
        };
        // A person's invite on a network that keeps favors: the plugin
        // hands on the record's bare steps. That a favor is on record is
        // said; the steps are not shown, and no amount is made of them.
        for steps in ["2000000", "1"] {
            let said = about(&used(steps));
            assert_eq!(said, "Made @bob. A favor is on record.", "{steps:?}");
            assert!(!said.contains(steps), "{said}");
        }
        // No favor on record (a host's sign-up; a network with no `favor`
        // service): the plugin hands on nothing, and none is spoken of.
        let said = about(&used(""));
        assert_eq!(said, "Made @bob.");
        assert!(!said.to_lowercase().contains("favor"));
    }

    #[test]
    fn amounts_go_both_ways() {
        assert_eq!(units("100", 4), Some(1_000_000));
        assert_eq!(units(" 0.5 ", 4), Some(5_000));
        assert_eq!(units(".5", 4), Some(5_000));
        assert_eq!(units("0", 4), Some(0));
        assert_eq!(units("", 4), None);
        assert_eq!(units("1,5", 4), None);
        assert_eq!(units("-1", 4), None);
        assert_eq!(units("1.00001", 4), None);
        assert_eq!(decimal(1_000_000, 4), "100");
        assert_eq!(decimal(10_224, 4), "1.0224");
        assert_eq!(decimal(5, 0), "5");
    }

    #[test]
    fn a_time_is_said_as_a_day_in_utc() {
        assert_eq!(when(0), "1970-01-01 00:00 UTC");
        assert_eq!(when(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(when(1_797_516_300), "2026-12-17 14:05 UTC");
    }

    #[test]
    fn the_link_begins_with_the_invite_apps_own_address() {
        assert_eq!(origin("net.example"), "https://invite.net.example");
        assert_eq!(
            origin("net.example:8443"),
            "https://invite.net.example:8443"
        );
        assert_eq!(
            origin("psibase.localhost"),
            "http://invite.psibase.localhost"
        );
        assert_eq!(
            origin("psibase.localhost:8092"),
            "http://invite.psibase.localhost:8092"
        );
    }
}
