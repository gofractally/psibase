//! Favor on a terminal: `favor`'s `/cli/cli.wasm`, which `clpsi` runs.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The screens: the people the signed-in account has a
//! tie with (each with its figures), one of them in full, what was
//! recorded (the newest first), the requests the account made, its
//! settings, and the forms: extending (changing, ending) good will,
//! recording a favor somebody showed you (a quote first, then a yes),
//! recording a favor returned, making a request.
//!
//! It asks its own app's plugin and nothing else, holds no logic of its
//! own, and says what a command answered in the plugin's sentence.
//!
//! A unit is a number and an amount a whole number of the unit's smallest
//! steps in everything the plugin gives and takes. This view is where a
//! person reads and types them, so it is the one place where the two are
//! words: an amount is written with its unit's places and letters
//! ([`Units::say`]), and what a person typed in a form's field becomes a
//! unit ([`Units::named`]) and an amount (`favor_core::typed`, the one
//! rule for it) before anything is asked, exactly and without a
//! floating-point number. The units are the
//! plugin's list ([`api::Api::units`]), read once.

use favor_client_api as api;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

/// A request's secret as a person copies and types it (51 characters, with
/// a check; never hex): the tree's ONE module for it, taken by path as
/// `psibase_vault` takes `wif.rs`, because this view links nothing of the
/// chain. Favor's line in its table is [`secret_text::FAVOR_REQUEST`].
#[allow(dead_code)]
#[path = "../../../../../rust/psibase/src/secret_text.rs"]
mod secret_text;

/// The rows one read asks for.
pub const PAGE: u32 = 25;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The people the account has a tie with.
    #[default]
    People,
    /// One of them: the row of that number.
    One(usize),
    History,
    Requests,
    Settings,
    /// A form is being filled in.
    Form(Form),
    /// A quote waits for a yes.
    Quoted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Extend,
    Favor,
    Return,
    Request,
}

impl Form {
    fn title(self) -> &'static str {
        match self {
            Form::Extend => "Extend good will",
            Form::Favor => "Record a favor somebody showed you",
            Form::Return => "Record a favor returned",
            Form::Request => "New request",
        }
    }
    fn labels(self) -> &'static [&'static str] {
        match self {
            Form::Extend => &[
                "Person",
                "Unit",
                "Good will (0 ends it)",
                "You keep (millionths)",
                "Pass favors on (y/n)",
            ],
            Form::Favor => &[
                "Who showed you the favor",
                "Unit",
                "Amount",
                "Note",
                "Request secret (if any)",
            ],
            Form::Return => &["Who returned the favor", "Unit", "Amount"],
            Form::Request => &[
                "Unit",
                "Amount (0: any)",
                "Good for (days)",
                "For (account, or empty)",
            ],
        }
    }
    fn about(self) -> &'static str {
        match self {
            Form::Extend => "Good will is how much favor you are willing to show somebody before any comes back. It is yours alone to set, and it binds nobody.",
            Form::Favor => "Somebody did something for you: put it on record. A way is looked for first (directly, or by way of people who pass favors on), and shown to you before anything is recorded.",
            Form::Return => "Somebody you have shown favors returned one, outside this app: put it on record. It lowers the favors you have shown them, and cannot be more than those.",
            Form::Request => "A request lets one favor you showed somebody be recorded by whoever holds its secret, once, until it runs out.",
        }
    }
}

/// What waits for `y`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Confirm {
    /// Ending the good will extended to a person in a unit.
    End(String, u16),
    /// The request of this name.
    Revoke([u8; 32]),
}

#[derive(Default)]
struct Ui {
    screen: Option<Screen>,
    mode: Mode,
    /// The plugin answered once: an empty list is "none", not "not known".
    loaded: bool,
    /// The built-in units, as the plugin listed them (once).
    units: Units,
    ties: Vec<api::Tie>,
    /// Where the next page of each list begins; none: it has no more.
    more_ties: Option<String>,
    selected: usize,
    entries: Vec<api::Entry>,
    more_entries: Option<String>,
    /// The first entry of the history that is shown.
    scroll: usize,
    requests: Vec<api::Request>,
    more_requests: Option<String>,
    chosen_request: usize,
    settings: Option<api::Settings>,
    fields: Vec<String>,
    focus: usize,
    /// The quote that waits for a yes, and the note it will carry.
    quote: Option<(api::Quote, String)>,
    /// That quote was asked for under a request's secret (set with every
    /// quote). The secret's text is not kept (its box was emptied when the
    /// quote came): this says only that there was one.
    quoted_under_a_secret: bool,
    /// The request this screen just made: its secret is shown from here.
    made: Option<api::Made>,
    /// The reference the plugin gave for the return that the open form
    /// is about: asked for once, and handed back with every try of it,
    /// so that trying again records once. A view makes none itself.
    reference: Option<[u8; 16]>,
    confirm: Option<Confirm>,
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

/// A command: it ends when the person approved it and the chain answered.
fn command() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

const HINT_PEOPLE: &str = "Enter: show   e: extend good will   f: record a favor   t: a favor returned   h: history   q: requests   s: settings   m: more   r: read again   Esc: leave";
const HINT_ONE: &str = "e: change good will   x: end it   f: record a favor they showed you   t: record a favor returned   Esc: back";
const HINT_HISTORY: &str = "Up, Down: scroll   m: older   r: read again   Esc: back";
const HINT_REQUESTS: &str = "n: new request   v: revoke   m: more   r: read again   Esc: back";
const HINT_SETTINGS: &str = "o: requests only, on or off   r: read again   Esc: back";
const HINT_FORM: &str = "type   Tab: next   Enter: go on   Esc: back";
const HINT_QUOTED: &str = "y: record it   Esc: back";
/// Said on going back from a quote that was asked for under a request's
/// secret: the secret's box is empty by then.
const SECRET_NOT_KEPT: &str =
    "The request's secret is not kept: paste it again to ask under that request.";

pub const NO_PEOPLE: &str =
    "Nobody yet. e extends somebody good will; f records a favor somebody showed you.";
pub const BALANCE: &str = "Favors should balance out: nothing here is a claim on anybody.";

// ---------------------------------------------------------------- words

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

/// The built-in units, as the plugin listed them: what this view writes
/// an amount with, and what it reads a typed unit from.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Units(pub Vec<api::Unit>);

impl Units {
    fn of(&self, code: u16) -> Option<&api::Unit> {
        self.0.iter().find(|unit| unit.code == code)
    }

    /// What a unit is written with: `USD`. A code the plugin did not list
    /// (there is none) is said as its number.
    pub fn letters(&self, code: u16) -> String {
        match self.of(code) {
            Some(unit) => unit.letters.clone(),
            None => format!("unit {code}"),
        }
    }

    /// An amount of a unit as its figure alone: `1.50`, `200.00`.
    pub fn figure(&self, amount: u64, code: u16) -> String {
        api::shown(amount, self.of(code).map_or(0, |unit| unit.places))
    }

    /// An amount of a unit: `1.50 USD`, `200.00 PSI`.
    pub fn say(&self, amount: u64, code: u16) -> String {
        format!("{} {}", self.figure(amount, code), self.letters(code))
    }

    /// The unit a person typed the letters of (`USD`, `usd`): one of the
    /// plugin's list, or none.
    pub fn named(&self, text: &str) -> Option<&api::Unit> {
        let text = text.trim();
        self.0
            .iter()
            .find(|unit| unit.letters.eq_ignore_ascii_case(text))
    }
}

/// Bytes as hex digits: for a LABEL only (see [`short`]). Nothing a person
/// types, copies or hands on is written so.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The first of a request's name, to tell requests apart on a line. It is
/// read, never typed and never handed to anybody.
fn short(name: &[u8; 32]) -> String {
    hex(&name[..6])
}

/// A request's secret as its maker reads it and hands it on: 51 letters
/// and digits that begin with `3`, with a check in them. Never hex.
pub fn secret_written(secret: &[u8; 32]) -> String {
    // (The module writes only a byte that is a secret's line of its table,
    // and Favor's is one: its tests hold the table, and this crate's that
    // a secret is written.)
    secret_text::secret_text(secret_text::FAVOR_REQUEST, secret)
        .expect("Favor's byte is a secret's line of the table")
}

/// Why what a person typed is not a request's secret
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotASecret {
    /// The sentence for the person. It has nothing of what was typed in it.
    pub words: &'static str,
    /// It looks like a private key. The sentence says "It was not sent
    /// anywhere; keep it to yourself", so whoever read it keeps nothing of
    /// it either: the box it was typed in is emptied, and it is not drawn
    /// again.
    pub private_key: bool,
}

/// What a person typed or pasted as a request's secret, as its 32 bytes;
/// or why it is not one. Here, and nowhere else, a secret is read from
/// text, and BEFORE anything is asked of the plugin: what is refused here
/// has gone nowhere. A private key pasted by mistake (a wallet's,
/// whichever) is refused and said to look like one.
pub fn secret_of(typed: &str) -> std::result::Result<[u8; 32], NotASecret> {
    use secret_text::NotIt;
    secret_text::secret_from_text(secret_text::FAVOR_REQUEST, typed).map_err(|why| NotASecret {
        words: match why {
            NotIt::PrivateKey => {
                "That looks like a private key, not a request's secret. \
                 It was not sent anywhere; keep it to yourself."
            }
            NotIt::Character | NotIt::Length => {
                "That is not a request's secret: \
                 one is 51 letters and digits and begins with 3."
            }
            NotIt::Check => {
                "That is not a request's secret: a character in it is wrong or missing."
            }
            // (Whole and well formed, and not Favor's. When the table has
            // another kind of secret, say here what it is: `kind(byte)`.
            // `Asked` is for a caller that names no kind of secret, which
            // this one does not.)
            NotIt::Other(_) | NotIt::Asked(_) => {
                "That is not a request's secret: it is a code of some other kind."
            }
        },
        private_key: why == NotIt::PrivateKey,
    })
}

/// The amount typed in a form, of the unit typed there: the number the
/// plugin takes, or the sentence that says what an amount of it is.
fn amount_of(text: &str, unit: &api::Unit) -> std::result::Result<u64, String> {
    match favor_core::typed(text, unit.places) {
        Some(amount) if amount <= api::MAX_AMOUNT => Ok(amount),
        Some(_) => Err("That is more than Favor records as one amount.".to_string()),
        None if unit.places == 0 => Err(format!(
            "An amount of {} is a whole number: digits only.",
            unit.letters
        )),
        None => Err(format!(
            "An amount of {} is digits, with at most {} after a point: {}.",
            unit.letters,
            unit.places,
            api::shown(10u64.pow(u32::from(unit.places)) + 1, unit.places)
        )),
    }
}

/// What stands between you and a person, in a sentence.
pub fn standing(tie: &api::Tie, units: &Units) -> String {
    let (peer, unit) = (&tie.peer, tie.unit);
    if tie.shown_to_you != 0 {
        format!(
            "Favor @{peer} showed you: {}. Return the favor when you can.",
            units.say(tie.shown_to_you, unit)
        )
    } else if tie.shown_by_you != 0 {
        format!(
            "Favors you have shown @{peer}: {}. @{peer} can return the favor.",
            units.say(tie.shown_by_you, unit)
        )
    } else {
        format!("You and @{peer} are even in {}.", units.letters(unit))
    }
}

/// A history entry, in a sentence: one for each of the seven kinds. A
/// number that is no kind's is not an entry (the plugin refuses an answer
/// that has one, so a view is given none): it is said as the error it is.
pub fn told(entry: &api::Entry, units: &Units) -> String {
    use favor_core::entry::{Kind, NO_SUCH_KIND};
    let (favor, peer) = (units.say(entry.amount, entry.unit), &entry.peer);
    let Some(kind) = Kind::of_number(entry.kind) else {
        return format!("{NO_SUCH_KIND} ({})", entry.kind);
    };
    match kind {
        Kind::ShownToYou => format!("@{peer} showed you a favor of {favor}"),
        Kind::ShownByYou => format!("You showed @{peer} a favor of {favor}"),
        Kind::PassedOn => format!("A favor of {favor} went by way of you, from @{} to @{}; you kept {}", entry.from, entry.to, units.figure(entry.earned, entry.unit)),
        Kind::ReturnRecorded => format!("You recorded that @{peer} returned a favor of {favor}"),
        Kind::Returned => format!("@{peer} recorded that you returned a favor of {favor}"),
        Kind::InviteShownToYou => format!("@{peer} invited you: the fuel and the welcome gift your account began with, a favor of {favor}"),
        Kind::InviteShownByYou => format!("You invited @{peer}: the fuel and the welcome gift, a favor of {favor}"),
    }
}

/// What follows the note of a favor you recorded, where those it went by
/// way of kept a part: what they kept, and what was put on your side (the
/// favor and that part). Nothing where nobody kept anything.
pub fn kept_on_the_way(entry: &api::Entry, units: &Units) -> String {
    if entry.kind == api::kind::SHOWN_TO_YOU && entry.sent > entry.amount {
        format!(
            "; {} was kept on the way: {} is on your side",
            units.say(entry.sent - entry.amount, entry.unit),
            units.say(entry.sent, entry.unit)
        )
    } else {
        String::new()
    }
}

/// A request that is listed can be used ("open") or has run out, by the
/// chain's time (`now`; 0: not known yet). One that was used or withdrawn
/// is not listed at all: the chain deletes it.
fn state_of(request: &api::Request, now: u32) -> &'static str {
    if now != 0 && request.expires_at < now {
        "ran out"
    } else {
        "open"
    }
}

// -------------------------------------------------------------- drawing

/// How many lines stand above the first row of a list.
const LIST_TOP: u16 = 4;
/// How many lines below the rows are kept for what was said.
const SAID_ROOM: u16 = 4;

fn hint_of(mode: Mode) -> &'static str {
    match mode {
        Mode::People => HINT_PEOPLE,
        Mode::One(_) => HINT_ONE,
        Mode::History => HINT_HISTORY,
        Mode::Requests => HINT_REQUESTS,
        Mode::Settings => HINT_SETTINGS,
        Mode::Form(_) => HINT_FORM,
        Mode::Quoted => HINT_QUOTED,
    }
}

fn redraw() {
    with(|ui| {
        let hint = hint_of(ui.mode);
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
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let said = Line::styled(format!("  {}", ui.message), Style::new().fg(if ui.failed { Color::LightRed } else { Color::Green }));
            let mut lines = Vec::new();
            let mut cursor = None;
            // A list: its rows are one line each, and what was said is shown whole below them.
            let mut list = false;
            let room = area.height.saturating_sub(LIST_TOP + SAID_ROOM).max(1) as usize;
            match ui.mode {
                Mode::People => {
                    list = true;
                    lines.push(Line::styled("Favor", head));
                    lines.push(Line::styled(format!("  The people you have a tie with. {BALANCE}"), dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(
                        format!("  {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>13} {:>13}", "Person", "Unit", "Showed you", "You showed", "You extend", "They extend", "Can flow to you", "Can flow back"),
                        dim,
                    ));
                    let first = (ui.selected + 1).saturating_sub(room);
                    for (row, tie) in ui.ties.iter().enumerate().skip(first).take(room) {
                        let text = format!(
                            "{} {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>13} {:>13}",
                            if row == ui.selected { ">" } else { " " },
                            format!("@{}", tie.peer),
                            ui.units.letters(tie.unit),
                            ui.units.figure(tie.shown_to_you, tie.unit),
                            ui.units.figure(tie.shown_by_you, tie.unit),
                            ui.units.figure(tie.you_extend, tie.unit),
                            ui.units.figure(tie.they_extend, tie.unit),
                            ui.units.figure(tie.can_flow_to_you, tie.unit),
                            ui.units.figure(tie.can_flow_to_them, tie.unit),
                        );
                        let y = LIST_TOP + (row - first) as u16;
                        if y < area.height {
                            term::hit(Rect::new(area.x, area.y + y, area.width, 1), format!("row:{row}"));
                        }
                        lines.push(if row == ui.selected { Line::styled(text, bold) } else { Line::from(text) });
                    }
                    if ui.ties.is_empty() && ui.loaded {
                        lines.push(Line::from(format!("  {NO_PEOPLE}")));
                    }
                    if ui.more_ties.is_some() {
                        lines.push(Line::styled("  There are more: m reads on.", dim));
                    }
                }
                Mode::One(row) => match ui.ties.get(row) {
                    Some(tie) => {
                        let (peer, letters) = (&tie.peer, ui.units.letters(tie.unit));
                        let figure = |name: String, amount: u64, about: &str| Line::from(format!("  {name:<30} {:>14} {letters}   {about}", ui.units.figure(amount, tie.unit)));
                        lines.push(Line::styled(format!("@{peer} · {letters}"), head));
                        lines.push(Line::from(""));
                        lines.push(Line::styled(format!("  {}", standing(tie, &ui.units)), bold));
                        lines.push(Line::from(""));
                        lines.push(figure("Favors they have shown you".into(), tie.shown_to_you, ""));
                        lines.push(figure("Favors you have shown them".into(), tie.shown_by_you, ""));
                        lines.push(figure("Good will you extend".into(), tie.you_extend, "yours to set: e"));
                        lines.push(figure("Good will they extend".into(), tie.they_extend, "theirs to set"));
                        lines.push(figure("Can flow to you".into(), tie.can_flow_to_you, "how much more favor they can show you"));
                        lines.push(figure(format!("Can flow back to @{peer}"), tie.can_flow_to_them, "how much favor you can show them"));
                        lines.push(Line::from(""));
                        let passes = |on: bool| if on { "yes" } else { "no" };
                        lines.push(Line::styled(
                            format!("  Favors between others may go by way of you toward @{peer}: {}; you keep {} millionths of each.", passes(tie.your_forwarding), tie.your_fee_ppm),
                            dim,
                        ));
                        lines.push(Line::styled(format!("  By way of @{peer} toward you: {}; they keep {} millionths.", passes(tie.their_forwarding), tie.their_fee_ppm), dim));
                        lines.push(Line::styled(format!("  {BALANCE}"), dim));
                    }
                    None => lines.push(Line::styled("  There is no such tie any more.", Style::new().fg(Color::LightRed))),
                },
                Mode::History => {
                    list = true;
                    lines.push(Line::styled("History", head));
                    lines.push(Line::styled("  What was recorded for you, the newest first.", dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {:<6} {:<21} {}", "No.", "When", "What"), dim));
                    for entry in ui.entries.iter().skip(ui.scroll.min(ui.entries.len().saturating_sub(1))).take(room) {
                        let note = if entry.memo.is_empty() { String::new() } else { format!("  “{}”", entry.memo) };
                        lines.push(Line::from(format!("  {:<6} {:<21} {}{note}{}", entry.id, when(entry.time), told(entry, &ui.units), kept_on_the_way(entry, &ui.units))));
                    }
                    if ui.entries.is_empty() && ui.loaded {
                        lines.push(Line::from("  Nothing was recorded yet."));
                    }
                    if ui.more_entries.is_some() {
                        lines.push(Line::styled("  There are older ones: m reads on.", dim));
                    }
                }
                Mode::Requests => {
                    list = true;
                    let now = ui.settings.as_ref().map_or(0, |settings| settings.server_time);
                    lines.push(Line::styled("Requests", head));
                    lines.push(Line::styled("  Whoever holds a request's secret may record one favor you showed them.", dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {:<14} {:<9} {:<16} {:<16} {}", "Request", "State", "Amount", "For", "Good until"), dim));
                    let first = (ui.chosen_request + 1).saturating_sub(room);
                    for (row, request) in ui.requests.iter().enumerate().skip(first).take(room) {
                        let text = format!(
                            "{} {:<14} {:<9} {:<16} {:<16} {}",
                            if row == ui.chosen_request { ">" } else { " " },
                            short(&request.hash),
                            state_of(request, now),
                            if request.amount == 0 { format!("any {}", ui.units.letters(request.unit)) } else { ui.units.say(request.amount, request.unit) },
                            if request.from.is_empty() { "anybody".to_string() } else { format!("@{}", request.from) },
                            when(request.expires_at),
                        );
                        lines.push(if row == ui.chosen_request { Line::styled(text, bold) } else { Line::from(text) });
                    }
                    if ui.requests.is_empty() && ui.loaded {
                        lines.push(Line::from("  No requests yet. n makes one."));
                    }
                    if ui.more_requests.is_some() {
                        lines.push(Line::styled("  There are more: m reads on.", dim));
                    }
                    let secret = match (&ui.made, ui.requests.get(ui.chosen_request)) {
                        (Some(made), Some(request)) if made.hash == request.hash => Some(made.secret),
                        (Some(made), None) => Some(made.secret),
                        (_, Some(request)) => request.secret,
                        _ => None,
                    };
                    if let Some(secret) = secret {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Its secret, for the person it is for:", dim));
                        lines.push(Line::styled(format!("  {}", secret_written(&secret)), bold));
                    }
                }
                Mode::Settings => {
                    lines.push(Line::styled("Settings", head));
                    lines.push(Line::from(""));
                    match &ui.settings {
                        Some(settings) => {
                            lines.push(Line::from(format!(
                                "  Requests only     {}",
                                if settings.request_only { "on: a favor you showed somebody is recorded only against a request of yours" } else { "off: anybody who has a way to you can record a favor you showed them" }
                            )));
                            lines.push(Line::from(format!(
                                "  Recording favors  {}",
                                if settings.routing_ready { "ready" } else { "not set up on this network yet: ties, favors returned and requests work" }
                            )));
                            lines.push(Line::from(format!("  The chain's time   {}", when(settings.server_time))));
                        }
                        None => lines.push(Line::styled("  Not known yet: r reads again.", dim)),
                    }
                }
                Mode::Form(form) => {
                    lines.push(Line::styled(form.title(), head));
                    lines.push(Line::from(""));
                    let width = form.labels().iter().map(|label| label.chars().count()).max().unwrap_or(0) + 3;
                    for (n, label) in form.labels().iter().enumerate() {
                        let value = ui.fields.get(n).cloned().unwrap_or_default();
                        lines.push(Line::from(format!("  {label:<width$}{value}")));
                        if 2 + (n as u16) < area.height {
                            term::hit(Rect::new(area.x, area.y + 2 + n as u16, area.width, 1), format!("field:{n}"));
                        }
                        if n == ui.focus {
                            cursor = Some(((2 + width + value.chars().count()) as u16, 2 + n as u16));
                        }
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::styled(format!("  {}", form.about()), dim));
                }
                Mode::Quoted => {
                    lines.push(Line::styled("Record this favor?", head));
                    lines.push(Line::from(""));
                    if let Some((quote, memo)) = &ui.quote {
                        lines.push(Line::from(format!("  @{} showed you a favor of {}.", quote.payee, ui.units.say(quote.amount, quote.unit))));
                        if quote.fee == 0 {
                            lines.push(Line::from("  It is recorded directly between the two of you."));
                        } else {
                            lines.push(Line::from(format!("  It goes by way of others, who keep {}: {} is put on your side.", ui.units.say(quote.fee, quote.unit), ui.units.say(quote.total, quote.unit))));
                        }
                        if !memo.is_empty() {
                            lines.push(Line::from(format!("  Note: “{memo}”")));
                        }
                        lines.push(Line::styled(format!("  Good until {}. y records it.", when(quote.expires_at)), dim));
                    }
                }
            }
            if list {
                let rows = (lines.len() as u16 + 1).min(area.height);
                frame.render_widget(Paragraph::new(lines), Rect::new(area.x, area.y, area.width, rows));
                frame.render_widget(Paragraph::new(said).wrap(Wrap { trim: false }), Rect::new(area.x, area.y + rows, area.width, area.height - rows));
            } else {
                lines.push(Line::from(""));
                lines.push(said);
                frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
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

fn refuse(words: impl Into<String>) {
    say(Err(pcp::Error::new(words.into())));
}

// ------------------------------------------------------------- the plugin

fn rest(info: &pcp::PageInfo) -> Option<String> {
    info.has_next_page.then(|| info.end_cursor.clone())
}

/// The first page of the people, and the settings. A failure is said (and
/// returned): what was read before stays, under the sentence.
async fn load() -> Result<()> {
    // The units are the plugin's own list, which does not change: once.
    if with(|ui| ui.units.0.is_empty()) {
        match plugin().units().await {
            Ok(units) => with(|ui| ui.units = Units(units)),
            Err(error) => {
                say(Err(error.clone()));
                return Err(error);
            }
        }
    }
    let people = plugin().people(Page::first(PAGE)).await;
    let settings = match &people {
        Ok(_) => plugin().settings().await,
        Err(error) => Err(error.clone()),
    };
    let result = match (people, settings) {
        (Ok(people), Ok(settings)) => with(|ui| {
            // The chosen person stays chosen where they are still there.
            let chosen = ui
                .ties
                .get(ui.selected)
                .map(|tie| (tie.peer.clone(), tie.unit));
            ui.more_ties = rest(&people.page_info);
            ui.ties = people.edges.into_iter().map(|edge| edge.node).collect();
            let found = chosen.and_then(|(peer, unit)| {
                ui.ties
                    .iter()
                    .position(|tie| tie.peer == peer && tie.unit == unit)
            });
            if let (Mode::One(_), Some(row)) = (ui.mode, found) {
                ui.mode = Mode::One(row);
            }
            ui.selected = found.unwrap_or(0);
            (ui.settings, ui.loaded) = (Some(settings), true);
            Ok(())
        }),
        (Err(error), _) | (_, Err(error)) => Err(error),
    };
    if let Err(error) = &result {
        say(Err(error.clone()));
    }
    result
}

async fn load_history(more: bool) {
    let page = match with(|ui| ui.more_entries.clone()).filter(|_| more) {
        Some(cursor) => Page::after(PAGE, cursor),
        None => Page::first(PAGE),
    };
    match plugin().history(page).await {
        Ok(read) => with(|ui| {
            if !more {
                ui.entries.clear();
            }
            // The first of what was just read is shown at the top.
            ui.scroll = ui.entries.len();
            ui.more_entries = rest(&read.page_info);
            ui.entries
                .extend(read.edges.into_iter().map(|edge| edge.node));
            ui.loaded = true;
        }),
        Err(error) => say(Err(error)),
    }
}

async fn load_requests(more: bool) {
    let page = match with(|ui| ui.more_requests.clone()).filter(|_| more) {
        Some(cursor) => Page::after(PAGE, cursor),
        None => Page::first(PAGE),
    };
    match plugin().requests(page).await {
        Ok(read) => with(|ui| {
            if !more {
                ui.requests.clear();
            }
            ui.more_requests = rest(&read.page_info);
            ui.requests
                .extend(read.edges.into_iter().map(|edge| edge.node));
            ui.chosen_request = ui.chosen_request.min(ui.requests.len().saturating_sub(1));
            ui.loaded = true;
            // A request made here that is not on the whole list was used
            // or withdrawn: its secret opens nothing, and is not shown.
            if ui.more_requests.is_none()
                && ui.made.as_ref().is_some_and(|made| {
                    !ui.requests.iter().any(|request| request.hash == made.hash)
                })
            {
                ui.made = None;
            }
        }),
        Err(error) => say(Err(error)),
    }
}

async fn more_people() {
    let Some(cursor) = with(|ui| ui.more_ties.clone()) else {
        return;
    };
    match plugin().people(Page::after(PAGE, cursor)).await {
        Ok(read) => with(|ui| {
            ui.more_ties = rest(&read.page_info);
            ui.ties.extend(read.edges.into_iter().map(|edge| edge.node));
        }),
        Err(error) => say(Err(error)),
    }
}

fn to(mode: Mode) {
    with(|ui| {
        ui.mode = mode;
        ui.message.clear();
        ui.failed = false;
    });
}

/// Opens a form, with what is known of the person it is about.
fn open(form: Form, back: Mode) {
    with(|ui| {
        // A form newly opened is a new thing to record.
        ui.reference = None;
        let tie = match back {
            Mode::One(row) => ui.ties.get(row).cloned(),
            _ => None,
        };
        // The unit begins as the tie's, or as the one an invite's favor is in.
        let letters = ui
            .units
            .letters(tie.as_ref().map_or(api::INVITE_UNIT, |tie| tie.unit));
        let peer = tie.as_ref().map(|tie| tie.peer.clone()).unwrap_or_default();
        ui.fields = match form {
            Form::Extend => match &tie {
                Some(tie) => vec![
                    peer,
                    letters,
                    ui.units.figure(tie.you_extend, tie.unit),
                    tie.your_fee_ppm.to_string(),
                    if tie.your_forwarding { "y" } else { "n" }.to_string(),
                ],
                None => vec![
                    peer,
                    letters,
                    String::new(),
                    "0".to_string(),
                    "y".to_string(),
                ],
            },
            Form::Favor => vec![peer, letters, String::new(), String::new(), String::new()],
            Form::Return => vec![peer, letters, String::new()],
            Form::Request => vec![letters, "0".to_string(), "7".to_string(), String::new()],
        };
        // The first field that is still to be typed.
        ui.focus = ui.fields.iter().position(String::is_empty).unwrap_or(0);
        ui.mode = Mode::Form(form);
        ui.message.clear();
        ui.failed = false;
    });
}

/// After a command: what is shown is read again, and its sentence said.
async fn after(done: Result<api::Done>, then: Mode) {
    match done {
        Ok(done) => {
            to(then);
            if load().await.is_ok() {
                say(Ok(done.text));
            }
        }
        Err(error) => say(Err(error)),
    }
}

/// Enter on a form.
async fn submit(form: Form) {
    let fields: Vec<String> = with(|ui| {
        ui.fields
            .iter()
            .map(|field| field.trim().to_string())
            .collect()
    });
    let field = |n: usize| fields.get(n).cloned().unwrap_or_default();
    // A REQUEST'S SECRET IS READ FIRST, before anything else of the form
    // is judged: a private key pasted by mistake is named and taken out of
    // its box WHATEVER ELSE IS WRONG (no amount yet, a unit that is not
    // one), and is never left drawn behind another refusal. A secret is
    // typed or pasted in its one written form; the plugin is given its
    // bytes, and nothing that is not one is given to anybody.
    let secret = match (form, field(4)) {
        (Form::Favor, typed) if !typed.is_empty() => match secret_of(&typed) {
            Ok(secret) => Some(secret),
            Err(not) => {
                // A private key is not kept here either: the box it was
                // typed in is emptied, so the screen drawn next has
                // nothing of it. (Anything else stays in its box, for the
                // person to mend.)
                if not.private_key {
                    with(|ui| ui.fields[4].clear());
                }
                return refuse(not.words);
            }
        },
        _ => None,
    };
    // Here, and nowhere else, what a person typed becomes a unit and an
    // amount: the unit by its letters, the amount by the unit's places.
    let (unit_at, amount_at) = match form {
        Form::Request => (0, 1),
        _ => (1, 2),
    };
    let Some(unit) = with(|ui| ui.units.named(&field(unit_at)).cloned()) else {
        return refuse(
            "That is not one of Favor's units. A unit is typed by its letters: USD, EUR, XAU (gold), BTC, PSI, HOUR.",
        );
    };
    let amount = match amount_of(&field(amount_at), &unit) {
        Ok(amount) => amount,
        Err(words) => return refuse(words),
    };
    let unit = unit.code;
    match form {
        Form::Extend => {
            let Ok(fee) = field(3).parse::<u32>() else {
                return refuse("What you keep is a whole number of millionths: 0 keeps nothing, 10000 keeps one in a hundred.");
            };
            let forwarding = match field(4).to_lowercase().as_str() {
                "y" | "yes" => true,
                "n" | "no" => false,
                _ => return refuse("Passing favors on is y or n."),
            };
            say(Ok("Waiting for your approval…".to_string()));
            after(
                command()
                    .extend(field(0), unit, amount, fee, forwarding)
                    .await,
                Mode::People,
            )
            .await;
        }
        Form::Favor => {
            say(Ok("Looking for a way…".to_string()));
            // The plugin makes the reference, and the quote carries it.
            match plugin().quote(field(0), unit, amount, secret).await {
                Ok(quote) => {
                    // THE SECRET'S TEXT IS NOT KEPT once a quote has come
                    // of it: its box is emptied, and what is left says
                    // only that there was one (so that going back from
                    // the quote says to paste it again).
                    with(|ui| {
                        ui.quote = Some((quote, field(3)));
                        ui.fields[4].clear();
                        ui.quoted_under_a_secret = secret.is_some();
                    });
                    to(Mode::Quoted);
                }
                Err(error) => say(Err(error)),
            }
        }
        Form::Return => {
            // One reference for this return, the plugin's: asked for
            // once, and handed back if the person tries again.
            let reference = match with(|ui| ui.reference) {
                Some(reference) => reference,
                None => match plugin().reference().await {
                    Ok(reference) => {
                        with(|ui| ui.reference = Some(reference));
                        reference
                    }
                    Err(error) => return say(Err(error)),
                },
            };
            say(Ok("Waiting for your approval…".to_string()));
            let done = command()
                .record_return(field(0), unit, amount, reference)
                .await;
            if done.is_ok() {
                with(|ui| ui.reference = None);
            }
            after(done, Mode::People).await;
        }
        Form::Request => {
            let Some(seconds) = field(2)
                .parse::<u32>()
                .ok()
                .filter(|days| (1..=30).contains(days))
                .map(|days| days * 86400)
            else {
                return refuse("A request is good for 1 to 30 days.");
            };
            say(Ok("Waiting for your approval…".to_string()));
            match command()
                .create_request(unit, amount, seconds, field(3))
                .await
            {
                Ok(made) => {
                    let text = made.done.text.clone();
                    let hash = made.hash;
                    with(|ui| ui.made = Some(made));
                    to(Mode::Requests);
                    load_requests(false).await;
                    with(|ui| {
                        ui.chosen_request = ui
                            .requests
                            .iter()
                            .position(|request| request.hash == hash)
                            .unwrap_or(0)
                    });
                    say(Ok(text));
                }
                Err(error) => say(Err(error)),
            }
        }
    }
}

/// `y` on a quote.
async fn record() {
    let Some((quote, memo)) = with(|ui| ui.quote.clone()) else {
        return to(Mode::People);
    };
    say(Ok("Waiting for your approval…".to_string()));
    let done = command().record_favor(quote, memo).await;
    if done.is_ok() {
        with(|ui| ui.quote = None);
    }
    after(done, Mode::People).await;
}

async fn confirmed(what: Confirm) {
    say(Ok("Waiting for your approval…".to_string()));
    match what {
        // Ending it keeps what you keep and whether you pass on as they are.
        Confirm::End(peer, unit) => {
            let kept = with(|ui| {
                ui.ties
                    .iter()
                    .find(|tie| tie.peer == peer && tie.unit == unit)
                    .map(|tie| (tie.your_fee_ppm, tie.your_forwarding))
            });
            let (fee, forwarding) = kept.unwrap_or((0, true));
            after(
                command().extend(peer, unit, 0, fee, forwarding).await,
                Mode::People,
            )
            .await;
        }
        Confirm::Revoke(hash) => match command().revoke_request(hash).await {
            Ok(done) => {
                // It is gone, and so is its secret from this screen.
                with(|ui| {
                    if ui.made.as_ref().is_some_and(|made| made.hash == hash) {
                        ui.made = None;
                    }
                });
                load_requests(false).await;
                say(Ok(done.text));
            }
            Err(error) => say(Err(error)),
        },
    }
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
            Mode::People | Mode::One(_) => match code {
                "y" | "Y" if confirm.is_some() => confirmed(confirm.expect("checked")).await,
                _ if confirm.is_some() => say(Ok("Nothing was changed.".to_string())),
                "e" => open(Form::Extend, mode),
                "f" => open(Form::Favor, mode),
                "t" => open(Form::Return, mode),
                "x" if mode != Mode::People => {
                    if let Mode::One(row) = mode {
                        if let Some(tie) = with(|ui| ui.ties.get(row).cloned()) {
                            let letters = with(|ui| {
                                ui.confirm = Some(Confirm::End(tie.peer.clone(), tie.unit));
                                ui.units.letters(tie.unit)
                            });
                            say(Ok(format!("End the good will you extend @{} in {letters}? What is on record between you stays. y: yes", tie.peer)));
                        }
                    }
                }
                "Esc" | "Left" | "Backspace" if mode != Mode::People => to(Mode::People),
                "Esc" => term::client().quit(),
                "Up" if mode == Mode::People => {
                    with(|ui| ui.selected = ui.selected.saturating_sub(1))
                }
                "Down" if mode == Mode::People => {
                    with(|ui| ui.selected = (ui.selected + 1).min(ui.ties.len().saturating_sub(1)))
                }
                "Enter" if mode == Mode::People => {
                    if let Some(row) =
                        with(|ui| (ui.selected < ui.ties.len()).then_some(ui.selected))
                    {
                        to(Mode::One(row));
                    }
                }
                "h" if mode == Mode::People => {
                    to(Mode::History);
                    load_history(false).await;
                }
                "q" if mode == Mode::People => {
                    to(Mode::Requests);
                    load_requests(false).await;
                }
                "s" if mode == Mode::People => to(Mode::Settings),
                "m" if mode == Mode::People => more_people().await,
                "r" => {
                    if load().await.is_ok() {
                        say(Ok(String::new()));
                    }
                }
                // A press on a row chooses it; on the chosen row, shows it.
                row if mode == Mode::People && row.starts_with("row:") => {
                    let row = row[4..].parse::<usize>().unwrap_or(0);
                    let again = with(|ui| {
                        std::mem::replace(
                            &mut ui.selected,
                            row.min(ui.ties.len().saturating_sub(1)),
                        ) == row
                    });
                    if again && with(|ui| row < ui.ties.len()) {
                        to(Mode::One(row));
                    }
                }
                _ => {}
            },
            Mode::History => match code {
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "Up" => with(|ui| ui.scroll = ui.scroll.saturating_sub(1)),
                "Down" => {
                    with(|ui| ui.scroll = (ui.scroll + 1).min(ui.entries.len().saturating_sub(1)))
                }
                "m" => load_history(true).await,
                "r" => load_history(false).await,
                _ => {}
            },
            Mode::Requests => match code {
                "y" | "Y" if confirm.is_some() => confirmed(confirm.expect("checked")).await,
                _ if confirm.is_some() => say(Ok("Nothing was changed.".to_string())),
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "Up" => with(|ui| ui.chosen_request = ui.chosen_request.saturating_sub(1)),
                "Down" => with(|ui| {
                    ui.chosen_request =
                        (ui.chosen_request + 1).min(ui.requests.len().saturating_sub(1))
                }),
                "n" => open(Form::Request, mode),
                "m" => load_requests(true).await,
                "r" => load_requests(false).await,
                "v" => match with(|ui| ui.requests.get(ui.chosen_request).cloned()) {
                    // Any request on the list is withdrawn so: one that
                    // can be used, and one that ran out and is only in the way.
                    Some(request) => {
                        with(|ui| ui.confirm = Some(Confirm::Revoke(request.hash)));
                        say(Ok(format!(
                            "Revoke request {}? It cannot be used any more. y: yes",
                            short(&request.hash)
                        )));
                    }
                    None => {}
                },
                _ => {}
            },
            Mode::Settings => match code {
                "Esc" | "Left" | "Backspace" => to(Mode::People),
                "o" => {
                    match with(|ui| ui.settings.as_ref().map(|settings| settings.request_only)) {
                        Some(on) => {
                            say(Ok("Waiting for your approval…".to_string()));
                            after(command().set_receiving(!on).await, Mode::Settings).await;
                        }
                        None => refuse("Not known yet: r reads again."),
                    }
                }
                "r" => {
                    if load().await.is_ok() {
                        say(Ok(String::new()));
                    }
                }
                _ => {}
            },
            Mode::Form(form) => {
                let last = form.labels().len() - 1;
                match code {
                    "Esc" => to(if form == Form::Request {
                        Mode::Requests
                    } else {
                        Mode::People
                    }),
                    "Tab" | "Down" => {
                        with(|ui| ui.focus = if ui.focus == last { 0 } else { ui.focus + 1 })
                    }
                    "BackTab" | "Up" => {
                        with(|ui| ui.focus = if ui.focus == 0 { last } else { ui.focus - 1 })
                    }
                    "Enter" => submit(form).await,
                    "Backspace" => with(|ui| {
                        let focus = ui.focus;
                        ui.fields[focus].pop();
                    }),
                    field if field.starts_with("field:") => {
                        with(|ui| ui.focus = field[6..].parse::<usize>().unwrap_or(0).min(last))
                    }
                    c if c.chars().count() == 1 && !key.ctrl => with(|ui| {
                        let focus = ui.focus;
                        ui.fields[focus].push_str(c);
                    }),
                    _ => {}
                }
            }
            Mode::Quoted => match code {
                "y" | "Y" => record().await,
                "Esc" | "Left" | "Backspace" => {
                    to(Mode::Form(Form::Favor));
                    // Back in the form the secret's box is empty. Said, so
                    // that a quote asked for again is not, unnoticed, one
                    // outside the request.
                    if with(|ui| ui.quoted_under_a_secret) {
                        say(Ok(SECRET_NOT_KEPT.to_string()));
                    }
                }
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
        // The client's messages only: what the plugin says changed was
        // changed by a command made here, after which this view reads again.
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

    /// The texts are an independent program's (Python's hashlib and
    /// integers), not this crate's own writing read back.
    const SECRET_5E: &str = "3MnfsPUEeohugugWiQn8SVWDy3TV8Ux4xgZiLi8mKxcFZW8GPh3";
    const KEY_5E: &str = "KzP9im5PQnHY5AHxEAqz1cJEfZVjaJ6DvPkwvLem8S9sbbSozvrb";
    /// The same key for its uncompressed public key: 51 characters, as a
    /// secret has
    const KEY_5E_PLAIN: &str = "5JXr6qW65Uw3WVPRJ2n5m6H95fB8qKprbkfxVQ2kyxzkBcCcS1b";
    /// A key of a wallet that the module's table does not list (byte 0x97)
    const KEY_5E_UNLISTED: &str = "65EyAAppgGVFcMke9N44hU4x9HLenXCzhTJS6qrNr39fXyDTzxY";
    /// The same 32 bytes as a code of a kind nobody has (byte 0x47)
    const OTHER_5E: &str = "3PjR3cvGWEP8pjGDczQ8Pp6ztA5CnBnwkKdparpfKcce4BqfQzv";

    /// What is refused: its sentence, and whether it is forgotten as a
    /// private key is.
    fn refused(typed: &str) -> (&'static str, bool) {
        let not = secret_of(typed).unwrap_err();
        (not.words, not.private_key)
    }

    #[test]
    fn a_secret_is_written_and_read_in_its_one_form_and_never_as_hex() {
        let mut name = [0u8; 32];
        (name[0], name[5], name[6]) = (0xc0, 0x0f, 0xff);
        // The label of a request's name: hex, six bytes.
        assert_eq!(hex(&name[..7]), "c0000000000fff");
        assert_eq!(short(&name), "c0000000000f");
        // A secret: written, and read back, pasted with a line's end too.
        assert_eq!(secret_written(&[0x5e; 32]), SECRET_5E);
        assert_eq!(secret_of(SECRET_5E), Ok([0x5e; 32]));
        assert_eq!(secret_of(&format!(" {SECRET_5E}\n")), Ok([0x5e; 32]));
        // (As a page or a message hands it over: a no-break space, a
        // character of no width.)
        assert_eq!(
            secret_of(&format!("\u{a0}{SECRET_5E}\u{200b}")),
            Ok([0x5e; 32])
        );
        assert_eq!(secret_of(&secret_written(&name)), Ok(name));
        // Hex is not read: neither 64 digits with a zero nor without one.
        let form =
            "That is not a request's secret: one is 51 letters and digits and begins with 3.";
        for typed in [
            hex(&name),
            "5e".repeat(32),
            "5E".repeat(32),
            String::new(),
            "3Mnfs".to_string(),
        ] {
            assert_eq!(refused(&typed), (form, false), "{typed}");
        }
    }

    #[test]
    fn what_is_not_a_secret_is_said_why_and_a_private_key_is_said_to_be_one() {
        // One character wrong: said, and the person may mend it.
        let wrong = SECRET_5E.replacen("ugug", "ugvg", 1);
        assert_eq!(
            refused(&wrong),
            (
                "That is not a request's secret: a character in it is wrong or missing.",
                false
            )
        );
        // A private key, in the form wallets write: said to look like
        // one, to be forgotten, and nothing of it is in the sentence.
        let (said, forgotten) = refused(KEY_5E);
        assert_eq!(said, "That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself.");
        assert!(forgotten);
        assert!(!said.contains(&KEY_5E[..6]) && !said.contains(&KEY_5E[20..26]));
        // The same key as its uncompressed form, and a key of a wallet
        // that no table here lists: 51 characters each, as a secret has.
        for key in [KEY_5E_PLAIN, KEY_5E_UNLISTED] {
            assert_eq!(key.len(), SECRET_5E.len());
            assert_eq!(refused(key), (said, true));
        }
        // Whole and well formed, of a kind nobody has.
        assert_eq!(
            refused(OTHER_5E),
            (
                "That is not a request's secret: it is a code of some other kind.",
                false
            )
        );
    }

    #[test]
    fn a_time_is_said_as_a_day_in_utc() {
        assert_eq!(when(0), "1970-01-01 00:00 UTC");
        assert_eq!(when(951_782_400), "2000-02-29 00:00 UTC");
        assert_eq!(when(1_797_516_300), "2026-12-17 14:05 UTC");
    }

    fn unit(code: u16, letters: &str, places: u8) -> api::Unit {
        api::Unit {
            code,
            letters: letters.into(),
            name: letters.into(),
            places,
        }
    }

    fn units() -> Units {
        Units(vec![
            unit(392, "JPY", 0),
            unit(414, "KWD", 3),
            unit(840, "USD", 2),
            unit(1000, "BTC", 8),
            unit(1002, "PSI", 4),
        ])
    }

    #[test]
    fn what_stands_between_two_people_is_said_in_favor_words() {
        let units = units();
        let mut tie = api::Tie {
            peer: "bob".into(),
            unit: 1002,
            shown_to_you: 200 * 10_000,
            shown_by_you: 0,
            ..Default::default()
        };
        assert_eq!(
            standing(&tie, &units),
            "Favor @bob showed you: 200.00 PSI. Return the favor when you can."
        );
        (tie.unit, tie.shown_to_you, tie.shown_by_you) = (840, 0, 350);
        assert_eq!(
            standing(&tie, &units),
            "Favors you have shown @bob: 3.50 USD. @bob can return the favor."
        );
        tie.shown_by_you = 0;
        assert_eq!(standing(&tie, &units), "You and @bob are even in USD.");
    }

    /// Each of the seven kinds has its sentence; a number that is no
    /// kind's is said as the error it is, and as no entry.
    #[test]
    fn an_entry_of_no_kind_is_said_as_the_error_it_is() {
        let units = units();
        let entry = |kind: u8| api::Entry {
            kind,
            unit: 840,
            peer: "bob".into(),
            from: "carol".into(),
            to: "erin".into(),
            amount: 150,
            ..Default::default()
        };
        for kind in favor_core::entry::KINDS {
            let said = told(&entry(kind.number()), &units);
            assert!(
                said.contains("1.50 USD") && !said.contains("none of Favor's"),
                "{said}"
            );
        }
        for number in [0, 8, 200] {
            assert_eq!(
                told(&entry(number), &units),
                format!("A record of Favor has a kind that is none of Favor's ({number})")
            );
        }
    }

    #[test]
    fn an_amount_is_written_with_its_units_places_and_letters() {
        let units = units();
        assert_eq!(units.say(1, 392), "1 JPY");
        assert_eq!(units.say(1, 840), "0.01 USD");
        assert_eq!(units.say(1, 414), "0.001 KWD");
        assert_eq!(units.say(1, 1000), "0.00000001 BTC");
        assert_eq!(units.say(150, 840), "1.50 USD");
        assert_eq!(units.say(20_000, 840), "200.00 USD");
        // No trailing zeros past the second place: one rule (favor-core `shown`).
        assert_eq!(units.say(100_000, 1000), "0.001 BTC");
        assert_eq!(units.say(100_000_000, 1000), "1.00 BTC");
        assert_eq!(units.say(12_345, 1002), "1.2345 PSI");
        assert_eq!(units.say(1_500, 414), "1.50 KWD");
        assert_eq!(units.say(7, 392), "7 JPY");
        // A unit that is not of the list is said by its number, whole.
        assert_eq!(units.say(150, 7), "150 unit 7");
    }

    #[test]
    fn a_typed_unit_is_one_of_the_list_by_its_letters() {
        let units = units();
        assert_eq!(units.named("USD").map(|unit| unit.code), Some(840));
        assert_eq!(units.named(" usd ").map(|unit| unit.code), Some(840));
        assert_eq!(units.named("Btc").map(|unit| unit.code), Some(1000));
        for not in ["", "US", "USDX", "840", "US D", "dollar"] {
            assert!(units.named(not).is_none(), "{not:?}");
        }
    }

    #[test]
    fn an_amount_that_is_not_one_of_the_unit_is_said_so() {
        let units = units();
        let (usd, yen) = (units.named("USD").unwrap(), units.named("JPY").unwrap());
        assert_eq!(amount_of("1.5", usd), Ok(150));
        assert_eq!(amount_of("90000000000000", usd), Ok(api::MAX_AMOUNT));
        assert_eq!(
            amount_of("90000000000000.01", usd).unwrap_err(),
            "That is more than Favor records as one amount."
        );
        assert_eq!(
            amount_of("1.505", usd).unwrap_err(),
            "An amount of USD is digits, with at most 2 after a point: 1.01."
        );
        assert_eq!(
            amount_of("1.5", yen).unwrap_err(),
            "An amount of JPY is a whole number: digits only."
        );
    }
}
