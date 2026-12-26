//! Favor on a terminal: `favor`'s `/cli/cli.wasm`, which `clpsi` runs.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. The screens: the people the signed-in account has a
//! tie with (each with its figures), one of them in full, what was
//! recorded (the newest first), the requests the account made, its
//! settings, and the forms: extending (changing, ending) good will and
//! accepting what the other extends, recording a favor somebody showed
//! you (a quote first, then a yes), recording a favor returned, making a
//! request.
//!
//! GOOD WILL IS AN OFFER AND AN ACCEPTANCE: what one extends counts as far
//! as the other accepts it. So beside the people there are three lists of
//! what was extended to the account and it has not made its own (`o`
//! goes from one to the next): by people it has a tie with, by anybody
//! else, and what it put aside. A tie of any of them is shown the same
//! way; `e` on it accepts (all, a part, none) and `a` puts it aside.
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

/// Which of the account's lists of ties is shown: its people, or one of
/// the three of what was extended to it and is not its own tie.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum List {
    /// The people the account has a tie with: the ties whose side it set.
    #[default]
    People,
    /// Extended to it by somebody it has a tie with, and not answered.
    Offers,
    /// Extended to it by anybody else, and not answered.
    FromOthers,
    /// What it put aside.
    Aside,
}

impl List {
    /// The list `o` goes to from this one.
    fn next(self) -> List {
        match self {
            List::People => List::Offers,
            List::Offers => List::FromOthers,
            List::FromOthers => List::Aside,
            List::Aside => List::People,
        }
    }
    fn title(self) -> &'static str {
        match self {
            List::People => "Favor",
            List::Offers => "Favor · good will extended to you",
            List::FromOthers => "Favor · good will extended to you by others",
            List::Aside => "Favor · put aside",
        }
    }
    fn about(self) -> String {
        match self {
            List::People => format!("The people you have a tie with. {BALANCE}"),
            List::Offers => OFFERS.to_string(),
            List::FromOthers => FROM_OTHERS.to_string(),
            List::Aside => ASIDE.to_string(),
        }
    }
    /// What is said where the list has nothing.
    fn none(self) -> &'static str {
        match self {
            List::People => NO_PEOPLE,
            List::Offers => NO_OFFERS,
            List::FromOthers => NO_OTHERS,
            List::Aside => NOTHING_ASIDE,
        }
    }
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
                "You accept of theirs (all, or an amount)",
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
            Form::Extend => "Good will is how much favor you are willing to show somebody before any comes back. It is yours alone to set, and it binds nobody. What they extend you counts only as far as you accept it: all accepts whatever they extend, an amount accepts that much, 0 none.",
            Form::Favor => "Somebody did something for you: put it on record. A way is looked for first (directly, or by way of people who pass favors on), and shown to you before anything is recorded.",
            Form::Return => "Somebody you have shown favors returned one, outside this app: put it on record. It lowers the favors you have shown them, and cannot be more than those.",
            Form::Request => "A request lets one favor you showed somebody be recorded by whoever holds its secret, once, until it runs out.",
        }
    }
}

/// What waits for `y`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Confirm {
    /// Ending the good will extended on this tie: the tie as it was shown
    /// when that was asked, whose other figures of the person's own side
    /// (what is accepted, kept and passed on) are sent as they are.
    End(api::Tie),
    /// Putting aside what a person extends in a unit.
    Aside(String, u16),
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
    /// Which list `ties` is a page of.
    list: List,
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

const HINT_PEOPLE: &str = "Enter: show   e: extend good will   f: record a favor   t: a favor returned   o: extended to you   h: history   q: requests   s: settings   m: more   r: read again   Esc: leave";
const HINT_OFFERS: &str = "Enter: show, then e accepts or a puts aside   o: next list   m: more   r: read again   Esc: your people";
const HINT_ONE: &str = "e: good will, yours and what you accept   x: end yours   a: put aside   f: record a favor they showed you   t: record a favor returned   Esc: back";
const HINT_HISTORY: &str = "Up, Down: scroll   m: older   r: read again   Esc: back";
const HINT_REQUESTS: &str = "n: new request   v: revoke   m: more   r: read again   Esc: back";
const HINT_SETTINGS: &str = "o: requests only, on or off   r: read again   Esc: back";
const HINT_FORM: &str = "type   Tab: next   Enter: go on   Esc: back";
const HINT_QUOTED: &str = "y: record it   Esc: back";

pub const NO_PEOPLE: &str =
    "Nobody yet. e extends somebody good will; f records a favor somebody showed you.";
pub const BALANCE: &str = "Favors should balance out: nothing here is a claim on anybody.";
pub const OFFERS: &str = "Good will people you have a tie with extend you, in a unit you have not answered in. None of it is in effect until you accept it.";
pub const FROM_OTHERS: &str =
    "Good will anybody else extends you. Anybody may; none of it is in effect until you accept it.";
pub const ASIDE: &str = "What you put aside. Nothing of it is in effect, and nobody was told.";
pub const NO_OFFERS: &str = "Nothing waits for your answer.";
pub const NO_OTHERS: &str = "Nobody else has extended you good will.";
pub const NOTHING_ASIDE: &str = "You have put nothing aside.";
pub const CANNOT_ASIDE: &str = "This is put aside only where you extend no good will on it and nothing stands between you. x ends your good will first.";
pub const HOW_MUCH: &str =
    "Say how much of the good will they extend you accept: all, or an amount (0: none).";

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

/// Bytes as a person reads them: hex digits. Only a view writes them so.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The first of a request's name, to tell requests apart on a line.
fn short(name: &[u8; 32]) -> String {
    hex(&name[..6])
}

/// What a person typed or pasted as a request's secret: 64 hex digits are
/// its 32 bytes. Here, and nowhere else, a secret is read from text.
pub fn secret_of(typed: &str) -> Option<[u8; 32]> {
    let digits = typed.as_bytes();
    if digits.len() != 64 {
        return None;
    }
    let mut secret = [0u8; 32];
    for (byte, pair) in secret.iter_mut().zip(digits.chunks_exact(2)) {
        let high = (pair[0] as char).to_digit(16)?;
        let low = (pair[1] as char).to_digit(16)?;
        *byte = (high * 16 + low) as u8;
    }
    Some(secret)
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

/// What is accepted of good will that is extended, as a person reads and
/// types it: `all` for whatever is extended (the most an amount may be),
/// and the figure otherwise.
pub fn accepted(amount: u64, unit: u16, units: &Units) -> String {
    if amount >= api::ACCEPT_ALL {
        "all".to_string()
    } else {
        units.figure(amount, unit)
    }
}

/// What a person typed as what they accept: `all`, or an amount of the unit.
fn accept_of(text: &str, unit: &api::Unit) -> std::result::Result<u64, String> {
    match text.trim() {
        "" => Err(HOW_MUCH.to_string()),
        all if all.eq_ignore_ascii_case("all") => Ok(api::ACCEPT_ALL),
        amount => amount_of(amount, unit),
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

fn hint_of(mode: Mode, list: List) -> &'static str {
    match mode {
        Mode::People if list != List::People => HINT_OFFERS,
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
        let hint = hint_of(ui.mode, ui.list);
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
                    lines.push(Line::styled(ui.list.title(), head));
                    lines.push(Line::styled(format!("  {}", ui.list.about()), dim));
                    lines.push(Line::from(""));
                    lines.push(Line::styled(
                        format!("  {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>11} {:>11} {:>13} {:>13}", "Person", "Unit", "Showed you", "You showed", "You extend", "They accept", "They extend", "You accept", "Can flow to you", "Can flow back"),
                        dim,
                    ));
                    let first = (ui.selected + 1).saturating_sub(room);
                    for (row, tie) in ui.ties.iter().enumerate().skip(first).take(room) {
                        let text = format!(
                            "{} {:<14} {:<7} {:>13} {:>13} {:>11} {:>11} {:>11} {:>11} {:>13} {:>13}",
                            if row == ui.selected { ">" } else { " " },
                            format!("@{}", tie.peer),
                            ui.units.letters(tie.unit),
                            ui.units.figure(tie.shown_to_you, tie.unit),
                            ui.units.figure(tie.shown_by_you, tie.unit),
                            ui.units.figure(tie.you_extend, tie.unit),
                            accepted(tie.they_accept, tie.unit, &ui.units),
                            ui.units.figure(tie.they_extend, tie.unit),
                            accepted(tie.you_accept, tie.unit, &ui.units),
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
                        lines.push(Line::from(format!("  {}", ui.list.none())));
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
                        // What is accepted of it stands under what is extended: the smaller of the two is in effect.
                        let accept = |name: String, amount: u64, about: &str| {
                            let (value, letters) = if amount >= api::ACCEPT_ALL { ("all".to_string(), " ".repeat(letters.chars().count())) } else { (ui.units.figure(amount, tie.unit), letters.clone()) };
                            Line::from(format!("  {name:<30} {value:>14} {letters}   {about}"))
                        };
                        lines.push(figure("Good will you extend".into(), tie.you_extend, "yours to set: e"));
                        lines.push(accept(format!("  of it @{peer} accepts"), tie.they_accept, "theirs to set; the smaller of the two is in effect"));
                        lines.push(figure("Good will they extend".into(), tie.they_extend, "theirs to set"));
                        lines.push(accept("  of it you accept".into(), tie.you_accept, "yours to set: e; the smaller of the two is in effect"));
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
                        lines.push(Line::styled(format!("  {}", hex(&secret)), bold));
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

/// A page of one of the account's lists of ties.
async fn read(list: List, page: Page) -> Result<pcp::Connection<api::Tie>> {
    match list {
        List::People => plugin().people(page).await,
        List::Offers => plugin().offers(page).await,
        List::FromOthers => plugin().offers_from_others(page).await,
        List::Aside => plugin().put_aside(page).await,
    }
}

/// The first page of the list that is shown (the people, or one of the
/// lists of what was extended), and the settings. A failure is said (and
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
    let people = read(with(|ui| ui.list), Page::first(PAGE)).await;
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
    match read(with(|ui| ui.list), Page::after(PAGE, cursor)).await {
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
                    // What you accept of theirs: as it is on a tie of
                    // your own. On one you have not answered or put aside
                    // it is yours to say now, and nothing is put there
                    // for you.
                    if ui.list == List::People {
                        accepted(tie.you_accept, tie.unit, &ui.units)
                    } else {
                        String::new()
                    },
                    tie.your_fee_ppm.to_string(),
                    if tie.your_forwarding { "y" } else { "n" }.to_string(),
                ],
                // (What is accepted is typed: no figure is put there.)
                None => vec![
                    peer,
                    letters,
                    String::new(),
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
    let typed_unit = unit.clone();
    let unit = unit.code;
    match form {
        Form::Extend => {
            // How much of what they extend is accepted: said, never assumed.
            let accept = match accept_of(&field(3), &typed_unit) {
                Ok(accept) => accept,
                Err(words) => return refuse(words),
            };
            let Ok(fee) = field(4).parse::<u32>() else {
                return refuse("What you keep is a whole number of millionths: 0 keeps nothing, 10000 keeps one in a hundred.");
            };
            let forwarding = match field(5).to_lowercase().as_str() {
                "y" | "yes" => true,
                "n" | "no" => false,
                _ => return refuse("Passing favors on is y or n."),
            };
            say(Ok("Waiting for your approval…".to_string()));
            after(
                command()
                    .extend(field(0), unit, amount, accept, fee, forwarding)
                    .await,
                Mode::People,
            )
            .await;
        }
        Form::Favor => {
            // A request's secret is typed or pasted as hex digits; the
            // plugin is given its bytes.
            let secret = match field(4).as_str() {
                "" => None,
                typed => match secret_of(typed) {
                    Some(secret) => Some(secret),
                    None => return refuse("That is not a request's secret (64 hex digits)."),
                },
            };
            say(Ok("Looking for a way…".to_string()));
            // The plugin makes the reference, and the quote carries it.
            match plugin().quote(field(0), unit, amount, secret).await {
                Ok(quote) => {
                    with(|ui| ui.quote = Some((quote, field(3))));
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
        // Ending it keeps what you accept, what you keep and whether you
        // pass on as they are.
        Confirm::End(tie) => {
            after(
                command()
                    .extend(
                        tie.peer,
                        tie.unit,
                        0,
                        tie.you_accept,
                        tie.your_fee_ppm,
                        tie.your_forwarding,
                    )
                    .await,
                Mode::People,
            )
            .await;
        }
        Confirm::Aside(peer, unit) => {
            after(command().set_aside(peer, unit).await, Mode::People).await;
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
                            let (peer, letters) = with(|ui| {
                                ui.confirm = Some(Confirm::End(tie.clone()));
                                (tie.peer.clone(), ui.units.letters(tie.unit))
                            });
                            say(Ok(format!("End the good will you extend @{peer} in {letters}? What is on record between you stays. y: yes")));
                        }
                    }
                }
                // Putting aside what this person extends: where you extend
                // nothing on the tie and nothing stands on it.
                "a" if mode != Mode::People => {
                    if let Mode::One(row) = mode {
                        if let Some(tie) = with(|ui| ui.ties.get(row).cloned()) {
                            if tie.you_extend != 0 || tie.shown_to_you != 0 || tie.shown_by_you != 0
                            {
                                refuse(CANNOT_ASIDE);
                            } else {
                                let letters = with(|ui| {
                                    ui.confirm = Some(Confirm::Aside(tie.peer.clone(), tie.unit));
                                    ui.units.letters(tie.unit)
                                });
                                say(Ok(format!("Put the good will @{} extends you in {letters} aside? It leaves your people and what waits for your answer, nothing of it is in effect, and @{} is told nothing. y: yes", tie.peer, tie.peer)));
                            }
                        }
                    }
                }
                "Esc" | "Left" | "Backspace" if mode != Mode::People => to(Mode::People),
                // From a list of what was extended, back to the people.
                "Esc" | "o"
                    if mode == Mode::People
                        && (code == "o" || with(|ui| ui.list != List::People)) =>
                {
                    with(|ui| {
                        ui.list = if code == "o" {
                            ui.list.next()
                        } else {
                            List::People
                        };
                        ui.ties.clear();
                        (ui.more_ties, ui.selected, ui.loaded) = (None, 0, false);
                        ui.message.clear();
                        ui.failed = false;
                    });
                    let _ = load().await;
                }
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
                "Esc" | "Left" | "Backspace" => to(Mode::Form(Form::Favor)),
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

    #[test]
    fn bytes_are_hex_digits_for_a_person_and_a_pasted_secret_is_its_bytes() {
        let mut name = [0u8; 32];
        (name[0], name[5], name[6]) = (0xc0, 0x0f, 0xff);
        assert_eq!(hex(&name[..7]), "c0000000000fff");
        assert_eq!(short(&name), "c0000000000f");
        assert_eq!(secret_of(&hex(&name)), Some(name));
        assert_eq!(secret_of(&"5E".repeat(32)), Some([0x5e; 32]));
        for typed in [
            "",
            "5e5e",
            &"5e".repeat(31),
            &"5e".repeat(33),
            &"5g".repeat(32),
        ] {
            assert_eq!(secret_of(typed), None, "{typed}");
        }
        // 64 bytes that are not 64 digits (a sign, a letter of two bytes).
        assert_eq!(secret_of(&format!("+{}", "5".repeat(63))), None);
        assert_eq!(secret_of(&"é".repeat(32)), None);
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
