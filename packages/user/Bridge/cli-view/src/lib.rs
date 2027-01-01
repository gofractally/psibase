//! The bridge on a terminal: `bridge`'s `/cli/cli.wasm`, the same module
//! under psicl and under the web terminal.
//!
//! The screens of `../MOCK.md`: what was RECEIVED AND IS NOT YET IN YOUR
//! BALANCE, with the transfers you were given below it (the first screen,
//! and the one the view opens on when something arrived); SEND to another
//! chain; what is ON ITS WAY; and the WRAPPED tokens here with what is
//! LOCKED here for other chains.
//!
//! A transfer from another chain is opened by ITS LINK, which carries
//! the chain, the number and the transfer's body. Enter on it receives
//! it: the plugin has the relay app prove it and sends the bridge's
//! `receive`, then takes it into the balance. Where the relay app cannot
//! prove it, its own sentence is shown. One that expired can be voided
//! here; one of yours that was voided there is taken back under ON ITS
//! WAY.
//!
//! It holds no logic: every key is a call to its own app's plugin, every
//! refusal is shown in the plugin's (or the service's) words, and it reads
//! again when the plugin says something changed.

use bridge_client_api::{self as api, events::ApiHandler as EventsHandler, state};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, kind, Page, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// How many transfers one call asks for. Those sent come the newest
/// first: the view reads the first page of them, says where the list
/// goes on, and asks for the page after it, of older ones, when the
/// person asks for more (`m`).
pub const PAGE: u32 = 20;
/// How many deposits, and how many wrapped tokens, one call asks for:
/// a page of each, as many as a page holds at most. The view reads the
/// first page of each, says where a list goes on, and asks for the next
/// page when the person asks for more (`m`).
pub const LISTED: u32 = pcp::page::MAX_PAGE;

// WHAT A LIST THAT GOES ON SAYS. The chain says only that there MAY be
// more: for the deposits it also says so where it stopped looking and
// nothing of the account's lies after. So no sentence says that more
// follow; and none says how much of the list the screen shows, which is
// not all of the rows read where the screen is short.

/// On the line of a list that goes on, where rows came (`shown` of them).
fn may_be_more(shown: usize) -> String {
    format!("There may be more than these {shown}.")
}
/// On that line where no row came: the chain has not looked at every
/// token yet. It stands in the place of the list's "nothing".
const NONE_SO_FAR: &str = "None among the tokens looked at so far; there may be more.";
/// The same in a list's count on the menu (never "0 or more").
const NONE_SO_FAR_COUNT: &str = "none so far; there may be more";
/// That line while a list's next rows are fetched.
const LOADING_MORE: &str = "Loading…";
/// On that line where rows are shown and the last press for more
/// brought none.
fn no_more_just_now(shown: usize) -> String {
    format!("No more among the tokens looked at just now; there may be more than these {shown}.")
}
/// On that line when a press for more failed: the reason as it was
/// given. A reason that ends its own sentence (".", "?" or "!") is given
/// no full stop more.
fn could_not_load_more(reason: &str) -> String {
    let reason = reason.trim();
    match reason.ends_with(['.', '?', '!']) {
        true => format!("Could not load more: {reason}"),
        false => format!("Could not load more: {reason}."),
    }
}
/// The key that brings a list's next rows, named on the line as a row
/// names its key.
const MORE_KEY: &str = "m more";

/// WHAT BECAME OF THE LAST PRESS FOR MORE of a list that goes on, as the
/// line of that list says it. A read of everything starts it again: what
/// was said of a press was said of the list as it was.
#[derive(Clone, Default, PartialEq)]
enum Press {
    /// None since the list was read, or the last one brought rows.
    #[default]
    Rest,
    /// The call is out: nothing more is asked until it is answered.
    Out,
    /// It brought no row, and more still follow.
    NoRow,
    /// It failed: the reason as it was given.
    Failed(String),
}

/// THE LINE THAT SAYS A LIST GOES ON: under the list's heading, before
/// its rows, and so in the place of its "nothing" where no row is shown
/// (`shown`: 0). It says what became
/// of the last press for more, and names the key that brings the next
/// rows wherever that key does something: not while the call is out,
/// and not while a text is typed on the screen (`key` false: there the
/// letter is a letter of the text, so neither the key's name is shown
/// nor is a click on the line that key).
/// Laid out by the screen's width, as every sentence of the view's.
fn goes_on_line(
    lines: &mut Vec<Line<'static>>,
    hits: &mut Vec<(usize, String)>,
    shown: usize,
    press: &Press,
    key: bool,
    width: usize,
) {
    let (text, works) = match (press, shown) {
        (Press::Out, _) => (LOADING_MORE.to_string(), false),
        (Press::Failed(reason), _) => (could_not_load_more(reason), true),
        (_, 0) => (NONE_SO_FAR.to_string(), true),
        (Press::NoRow, shown) => (no_more_just_now(shown), true),
        (Press::Rest, shown) => (may_be_more(shown), true),
    };
    let style = Style::new().fg(match press {
        Press::Failed(_) => Color::LightRed,
        _ => Color::DarkGray,
    });
    let works = works && key;
    let mut rows = wrapped(&text, width);
    if works {
        // (The key after the sentence, on its last line where it fits.)
        let last = rows.last_mut().expect("there is a line");
        if last.chars().count() + 3 + MORE_KEY.chars().count() <= width {
            last.push_str("   ");
            last.push_str(MORE_KEY);
        } else {
            rows.push(MORE_KEY.to_string());
        }
    }
    for row in rows {
        if works {
            hits.push((lines.len(), "m".to_string()));
        }
        lines.push(Line::styled(format!("  {row}"), style));
    }
}

/// Where a list goes on after an answer: the cursor its next page is
/// asked after. None: the answer was the list's last page.
fn next_of(info: &pcp::PageInfo) -> Option<String> {
    (info.has_next_page && !info.end_cursor.is_empty()).then(|| info.end_cursor.clone())
}

/// The fields of the send form, in order.
const TOKEN: usize = 0;
const AMOUNT: usize = 1;
const TO: usize = 2;
const DAYS: usize = 3;
const LABELS: [&str; 4] = ["Token", "Amount", "To", "Valid for (days)"];

#[derive(Clone, Default, PartialEq)]
enum Mode {
    /// The four screens, to choose from.
    #[default]
    Menu,
    /// Screen 1: the form, and which field is typed into.
    /// `seen`: a network not sent to before, as it was just shown to the
    /// person (its address and what this network has of it): Enter again
    /// sends to it.
    Send {
        fields: [String; 4],
        focus: usize,
        seen: Option<api::ChainSeen>,
    },
    /// Screen 2: which transfer is selected.
    Sent(usize),
    /// The first screen: which row is selected, of what was received and
    /// is not yet in the balance, and then of the transfers given.
    Waiting(usize),
    /// The same screen, typing or pasting a link. `back`: the mark the
    /// screen goes back to, as it was when the field opened.
    Link { text: String, back: usize },
    /// The same screen, typing the provider of a chain (its id): the
    /// root host of a network that runs it.
    Provider {
        chain: String,
        root: String,
        back: usize,
    },
    /// Screen 4: which wrapped token is selected.
    Holdings(usize),
}

#[derive(Default)]
struct Ui {
    screen: Option<Screen>,
    mode: Mode,
    /// HOW MANY TIMES A SCREEN OR A FIELD WAS ENTERED ([`enter`]). A
    /// key's handler that waits for a call notes it before the call and
    /// compares after ([`entered`]): another number, and the person left
    /// the screen, or the field, the key was pressed on. Also where they
    /// opened one of the same kind since: a form left and another opened
    /// is another form.
    entered: u64,
    /// THE FORM WHOSE ENTER IS OUT, by its number: a call that Enter
    /// made (a network kept, the send, a network looked at) is not
    /// answered yet. While it is not, Enter on that form does nothing.
    out: Option<u64>,
    signed_in: bool,
    loaded: bool,
    sent: Vec<api::Progress>,
    waiting: Vec<api::Waiting>,
    /// Where the transfers sent go on: the cursor their next page, of
    /// older ones, is asked after. None: every one is shown.
    more_sent: Option<String>,
    /// What became of the last press for more of the transfers sent.
    press_sent: Press,
    /// Whether more transfers given follow those held here: the first
    /// [`PAGE`] of them, and the plugin's answer says whether that is
    /// all. The menu's count says so.
    more_waiting: bool,
    /// A transfer opened by its link with nobody signed in: shown, not kept.
    shown: Option<api::Waiting>,
    deposits: Vec<api::Deposit>,
    /// Where the deposits go on: the cursor their next page is asked
    /// after. None: every one is shown.
    more_deposits: Option<String>,
    /// What became of the last press for more of the deposits.
    press_deposits: Press,
    /// How many times everything was read: the answer to a next page that
    /// was asked before a read belongs to the lists as they were.
    reads: u64,
    /// THE MARKED ROW WENT AWAY: the number of the place it had on its
    /// screen, for ↑ and ↓ ([`moved`]). Read only while nothing is
    /// marked: a read that finds a marked row gone writes it anew, and
    /// so does `f` on a transfer that is only shown.
    gone: Option<usize>,
    /// A TRANSFER JUST OPENED BY ITS LINK: the read that shows it marks
    /// it ([`load`]). Wanted until the first read that began after the
    /// link was kept is in.
    wanted: Option<Wanted>,
    /// A TRANSFER JUST SENT, the same way, on the screen of what is on
    /// its way: by the chain it went to and its number.
    wanted_sent: Option<WantedSent>,
    /// THE TRANSFER JUST SENT IS NOT AMONG THOSE LISTED: the read that
    /// began after the send did not show it ([`NotListed`]). The screen
    /// of what is on its way says so under its heading, and shows the
    /// transfer's link there, until that screen is left ([`enter`]).
    not_listed: Option<NotListed>,
    /// The other chains this device knows, as they are shown.
    chains: Vec<api::ChainSeen>,
    holdings: Held,
    message: String,
    failed: bool,
    /// The keys the client's line was last told ([`show_hint`]).
    hint: String,
}

/// A transfer just opened by its link, by what it is: its chain and its
/// number. `asked`: a read has begun since the link was kept. That read
/// ends the want, whether or not it shows the transfer; one that was out
/// when the link was kept, and does not show it, does not.
struct Wanted {
    chain: String,
    seq: u64,
    asked: bool,
}

/// A transfer just sent, by what names it: the chain it went to and its
/// number there, as the plugin's receipt gives them. (Not its link: two
/// transfers alike, to two networks, with like numbers have one link.)
/// `network`: that network as the person typed it after the @, which is
/// how "Sent …" names it. `asked`: as [`Wanted`]'s.
/// `mark`: its screen was opened for it (the form was still the one
/// shown when the send was answered), so the read that shows it marks
/// it. `link`: the receipt's, which the screen shows where no row of the
/// transfer is listed to show it. `said`: the view's line after the
/// send, once it is said, and with it the line that says where the
/// transfer is finished, where the client did not finish it itself
/// (see [`load`]).
struct WantedSent {
    chain: String,
    seq: u64,
    network: String,
    asked: bool,
    mark: bool,
    link: String,
    said: Option<(String, Option<String>)>,
}

/// A transfer just sent that no row lists: what the screen of what is on
/// its way says of it, by its chain and number, with the network as the
/// person typed it. `link`: the receipt's, the one thing the transfer is
/// received with on the other network, which no row is there to show.
/// Empty where the client said that the transfer arrived: nothing is
/// received with it any more.
struct NotListed {
    chain: String,
    seq: u64,
    network: String,
    link: String,
}

/// Said where the read that began after a link was kept does not show
/// its transfer: the first rows of the transfers given are listed, and
/// it is not one of them.
const KEPT_NOT_LISTED: &str = "Kept. It is not among the transfers listed here.";

/// Its twin on the screen of what is on its way, where the read that
/// began after a send does not show the transfer sent. The newest are
/// listed first, so a transfer this device kept is there; one it could
/// not keep is not (the plugin's receipt says so too). BY ITS NUMBER AND
/// ITS NETWORK, as "Sent …" names them: a number counts the transfers
/// to one network, and a row listed here may show the same number, of
/// another network's transfer.
fn sent_not_listed(seq: u64, network: &str) -> String {
    format!("Number {seq} to {network} is not among the transfers listed here.")
}

/// Said under it, over the receipt's link: no row shows that link, and
/// the transfer is received with nothing else.
const ITS_LINK: &str = "Anyone can receive it on the other network with this link. Keep the link: the transfer is not received without it.";

/// Said after "Sent …" where the transfer is not among those listed and
/// another screen is the one shown (the form was left while the send was
/// out): where the link is.
const LINK_THERE: &str =
    "It is not among the transfers listed here. Its link is shown under \"On its way\".";

/// Said of a send whose receipt has no number: the plugin keeps no row
/// of such a transfer, and the receipt has no link. Nothing is said of
/// finishing it anywhere: no place lists it.
const NO_NUMBER: &str = ". Its number could not be read: it is not listed on this device.";

/// What is here for anybody, as the screen holds it: the wrapped tokens
/// read so far, where they go on, and what is locked.
#[derive(Default)]
struct Held {
    wrapped: Vec<api::WrappedToken>,
    /// The cursor the next page of the wrapped tokens is asked after.
    /// None: every one is shown.
    more: Option<String>,
    /// What became of the last press for more of the wrapped tokens.
    press: Press,
    locked: Vec<api::Locked>,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
    static READ: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

/// What the CLIENT says after finishing a transfer on the other network
/// (its request `carry`, which the terminal client answers: it receives
/// the transfer there as the person's own account, or says what stands in
/// the way). None: this client has no such request (the browser's
/// terminal), or could not be asked.
async fn carried(network: &str, seq: Option<u64>, link: &str) -> Option<(bool, String)> {
    let body = link
        .split(['?', '&'])
        .find_map(|part| part.strip_prefix("body="))
        .unwrap_or_default()
        .to_string();
    let answer = Remote::new(pcp::envelope::HOST)
        .timeout(0)
        .call_raw("carry", psio::to_pssz(&(network.to_string(), seq?, body)))
        .await
        .ok()?;
    // (`Carried { arrived: bool, text: String }`, read as its two members.)
    psio::from_pssz::<(bool, String)>(&answer)
        .ok()
        .filter(|(_, text)| !text.is_empty())
}

/// The bridge's page on this network, as a person opens it: `network` is
/// the node's host as the client names it. An app is used in Home, never at
/// its own address: the page is the bridge's place in the network's Home.
fn page_of(network: &str, query: &str) -> String {
    match network.is_empty() {
        true => format!(
            "the bridge's page{}",
            if query.is_empty() {
                String::new()
            } else {
                format!(" (/{query})")
            }
        ),
        false => format!("https://home.{network}/@bridge/{query}"),
    }
}

/// A value as an address carries it.
fn query_value(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn plugin() -> api::api::Proxy<Remote> {
    // (A transaction waits for the user: no limit of the view's.)
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

const MENU_HINT: &str =
    "w arrived and waiting   s send   o sent   h other networks' tokens   Esc leave";
const SEND_HINT: &str = "Tab the next field   Enter send   Esc back";
const PROVIDER_HINT: &str =
    "type that network's address (example.org:8443)   Enter keep   Esc cancel";
const LINK_HINT: &str = "paste the link the sender gave you   Enter open   Esc cancel";

/// The keys of the screen as it is now. A KEY IS NAMED ONLY WHERE IT
/// DOES SOMETHING. `m`: while the screen's list goes on and no call for
/// more of it is out. The keys of a row (Enter, `p`, `v`, `f`; `t`; `b`):
/// while a row is marked; `p`, `v` and `f` are a transfer's, and are not
/// named while a deposit is marked. WHERE NOTHING IS MARKED (its row was taken,
/// received or forgotten, or went away; or the transfer just opened or
/// sent is not shown) they do nothing, and the line names the arrows,
/// which mark a row again; where the screen has no row, not those either.
fn hint_of(ui: &Ui) -> String {
    // (The list goes on, and a press of `m` would ask for more of it.)
    let asks = |more: &Option<String>, press: &Press| more.is_some() && *press != Press::Out;
    // (Each key with whether it is named now, in the line's order.)
    let line = |keys: &[(bool, &str)]| {
        let named: Vec<&str> = keys
            .iter()
            .filter(|(named, _)| *named)
            .map(|(_, key)| *key)
            .collect();
        named.join("   ")
    };
    match &ui.mode {
        Mode::Menu => MENU_HINT.to_string(),
        Mode::Send { .. } => SEND_HINT.to_string(),
        Mode::Sent(selected) => line(&[
            (!ui.sent.is_empty(), "↑↓ a transfer"),
            (
                *selected < ui.sent.len(),
                "t take back one that was not received",
            ),
            (asks(&ui.more_sent, &ui.press_sent), "m more"),
            (true, "r read again   Esc back"),
        ]),
        Mode::Waiting(selected) => {
            let rows = before_links(ui) + waiting_rows(ui).len();
            let marked = *selected < rows;
            // (The mark is on a transfer given, not on a deposit.)
            let transfer = marked && *selected >= before_links(ui);
            line(&[
                (marked, "Enter take or receive"),
                (!marked && rows > 0, "↑↓ a row"),
                (asks(&ui.more_deposits, &ui.press_deposits), "m more"),
                (true, "l open a link"),
                (transfer, "p address   v cancel   f forget"),
                (true, "r read again   Esc back"),
            ])
        }
        Mode::Link { .. } => LINK_HINT.to_string(),
        Mode::Provider { .. } => PROVIDER_HINT.to_string(),
        Mode::Holdings(selected) => {
            let rows = ui.holdings.wrapped.len();
            line(&[
                (rows > 0, "↑↓ a token"),
                (*selected < rows, "b send it back"),
                (asks(&ui.holdings.more, &ui.holdings.press), "m more"),
                (true, "r read again   Esc back"),
            ])
        }
    }
}

/// THE CLIENT'S LINE OF KEYS says the keys of the screen as it is now.
/// It is sent when a screen is entered (`always`), and again whenever
/// what it should say has changed without that: a list of the screen
/// goes on, or no longer does, or a call for more of it goes out or
/// comes back; or a row is marked, or none is any longer.
fn show_hint(always: bool) {
    let hint = with(|ui| {
        let hint = hint_of(ui);
        let changed = ui.hint != hint;
        ui.hint.clone_from(&hint);
        (always || changed).then_some(hint)
    });
    if let Some(hint) = hint {
        term::client().hint(hint);
    }
}

fn enter(mode: Mode) {
    with(|ui| {
        // (That the transfer just sent is not listed, and its link, are
        // shown on the screen of what is on its way: leaving that screen
        // ends them. Until it was shown they are kept.)
        if matches!(ui.mode, Mode::Sent(_)) {
            ui.not_listed = None;
        }
        ui.mode = mode;
        ui.entered += 1;
    });
    show_hint(true);
}

/// The number of the screen, or the field, that is shown now. A handler
/// that waited for a call compares it with the number it noted before
/// the call: where it is another, the person left meanwhile, and the
/// handler opens no screen and puts none back.
fn entered() -> u64 {
    with(|ui| ui.entered)
}

/// The calls of this form's Enter are answered: it takes Enter again.
fn answered(form: u64) {
    with(|ui| {
        if ui.out == Some(form) {
            ui.out = None;
        }
    });
}

/// The network a form's To names: what stands after the @, as the
/// plugin reads an address (no spaces around it, in small letters).
/// Empty: it names none.
fn network_of(to: &str) -> String {
    to.split_once('@')
        .map(|(_, network)| network.trim().to_lowercase())
        .unwrap_or_default()
}

fn new_form() -> Mode {
    let mut fields: [String; 4] = Default::default();
    fields[DAYS] = api::DEFAULT_DAYS.to_string();
    Mode::Send {
        fields,
        focus: TOKEN,
        seen: None,
    }
}

/// A chain's id, short enough for a row.
fn short(chain: &str) -> String {
    match chain.get(..8) {
        Some(first) if chain.len() > 8 => format!("{first}…"),
        _ => chain.to_string(),
    }
}

/// A day, from seconds since 1970: 2026-12-08.
pub fn day_of(seconds: i64) -> String {
    // (Days to a civil date: the era of 400 years, as every calendar routine does it.)
    let z = seconds.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    format!(
        "{:04}-{:02}-{:02}",
        yoe + era * 400 + i64::from(m <= 2),
        m,
        d
    )
}

/// ANOTHER CHAIN, AS IT IS SHOWN: never by its id alone. The name it has
/// proven through the channel ("calls itself"), and beside it the DNS
/// name of the provider the person entered for it, which is the host
/// this device actually reaches. Nothing compares the two. Where another
/// chain here uses the same name, the provider comes first and a short
/// id goes with it, and the line says so.
pub fn chain_words(seen: Option<&api::ChainSeen>, id: &str) -> String {
    let none = api::ChainSeen::default();
    let seen = seen.unwrap_or(&none);
    let provider = if seen.provider.is_empty() {
        "address not known".to_string()
    } else {
        seen.provider.clone()
    };
    if seen.name.is_empty() {
        return format!("name not confirmed yet · {provider}");
    }
    let name = format!(
        "calls itself {}, as of {}",
        seen.name,
        day_of(seen.name_time)
    );
    match seen.same_name {
        true => format!(
            "{provider} · id {} · {name} (another network here uses the same name)",
            short(id)
        ),
        false => format!("{name} · {provider}"),
    }
}

fn chain_of_ui(ui: &Ui, id: &str) -> String {
    chain_words(ui.chains.iter().find(|seen| seen.chain == id), id)
}

/// `text` in lines of at most `width` characters, broken between words.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is a line");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// How far a transfer from another chain is, in a row.
fn waiting_state(row: &api::Waiting) -> String {
    match row.state.as_str() {
        state::RECEIVED => "Received.".to_string(),
        state::READY => "Ready: Enter receives it.".to_string(),
        state::WAITING => "Sent only a moment ago: it can be received shortly.".to_string(),
        state::EXPIRED => {
            "Expired, not received. v voids it; its sender then takes it back.".to_string()
        }
        state::VOIDED => {
            "Cancelled: it was not received in time. Its sender takes it back.".to_string()
        }
        state::LOST => "Expired, and the time to void it has passed.".to_string(),
        state::NOT_SENT => "That network knows no such transfer.".to_string(),
        state::NOT_RECEIVED => {
            "Not received here yet. p enters that network's address, to see more and to receive it."
                .to_string()
        }
        _ => format!("Not known: {}", row.problem),
    }
}

/// What a transfer from another chain says, where its link said: for the
/// row. None: the link did not say, or it is not a transfer but that
/// chain's word about one; then [`waiting_about`] says which, below the row.
fn waiting_what(row: &api::Waiting) -> Option<String> {
    (row.has_body && !row.receiver.is_empty())
        .then(|| format!("{} {} for {}", row.amount, row.token_name, row.receiver))
}

fn waiting_about(row: &api::Waiting) -> Option<&'static str> {
    match (row.has_body, row.receiver.is_empty()) {
        (false, _) => Some("This link is incomplete: it does not say what the transfer is, so it cannot be received from here."),
        (true, true) => Some("Not a transfer: that network's word that a transfer sent from here did not arrive in time."),
        (true, false) => None,
    }
}

/// The transfers of the screen: those the user was given, and one opened by its link.
fn waiting_rows(ui: &Ui) -> Vec<&api::Waiting> {
    ui.waiting.iter().chain(ui.shown.iter()).collect()
}

/// How many rows of the first screen come before the transfers given:
/// what is in the deposit.
fn before_links(ui: &Ui) -> usize {
    ui.deposits.len()
}

/// The number of a screen's mark where NO ROW IS MARKED: the row it was
/// on went away, or a link was just kept, or a transfer just sent, and
/// its transfer is not shown (not yet, or not among those listed). No
/// row has this number, so Enter and the other keys of a row do nothing;
/// ↑ and ↓ mark a row again.
const NO_ROW: usize = usize::MAX;

/// WHAT A SCREEN'S MARK IS ON, by what the row is and not by its number:
/// a read replaces the lists, and the mark has to stay with its row.
enum Marked {
    /// A deposit: its token, and its place among the deposits.
    Deposit(u32, usize),
    /// A transfer given: its chain and its number, and its place among
    /// the transfers.
    Transfer(String, u64, usize),
    /// A wrapped token, on the tokens' screen, and its place there.
    Wrapped(u32, usize),
    /// A transfer sent, on the screen of what is on its way: the chain
    /// it went to and its number, and its place there.
    Sent(String, u64, usize),
    /// No row of any of these screens.
    Nothing,
}

fn marked(ui: &Ui) -> Marked {
    match &ui.mode {
        // (While a link or a network's address is typed, the mark is the
        // one the screen goes back to.)
        Mode::Waiting(selected)
        | Mode::Link { back: selected, .. }
        | Mode::Provider { back: selected, .. } => {
            let given = selected
                .checked_sub(ui.deposits.len())
                .and_then(|place| waiting_rows(ui).get(place).map(|row| (*row, place)));
            match (ui.deposits.get(*selected), given) {
                (Some(deposit), _) => Marked::Deposit(deposit.token, *selected),
                (None, Some((row, place))) => {
                    Marked::Transfer(row.from_chain.clone(), row.seq, place)
                }
                (None, None) => Marked::Nothing,
            }
        }
        Mode::Holdings(selected) => ui
            .holdings
            .wrapped
            .get(*selected)
            .map_or(Marked::Nothing, |token| {
                Marked::Wrapped(token.token, *selected)
            }),
        Mode::Sent(selected) => ui.sent.get(*selected).map_or(Marked::Nothing, |row| {
            Marked::Sent(row.to_chain.clone(), row.seq, *selected)
        }),
        _ => Marked::Nothing,
    }
}

/// The number of the first screen's mark as it is now; while a network's
/// address is typed, the one the screen goes back to. None: another
/// screen is shown, or a link is being typed. A handler that waited for
/// a call, and finds the person where they were ([`entered`]), reads it
/// again with this: what it knew before the call may be another row's
/// number now.
fn marked_now() -> Option<usize> {
    with(|ui| match &ui.mode {
        Mode::Waiting(selected) | Mode::Provider { back: selected, .. } => Some(*selected),
        _ => None,
    })
}

/// Where a screen's mark is after a read.
#[derive(Clone, Copy, PartialEq)]
enum After {
    /// On the same row: its number now.
    Same(usize),
    /// Its row went away: the number of the place it had on the screen.
    Gone(usize),
    /// It was on no row of these lists before.
    NoRow,
}

/// WHERE THE MARK IS AFTER A READ, for what it was on before (`was`): on
/// THE SAME ROW where that row is still shown. Where it is not (taken,
/// received, forgotten, or gone by another's doing), NOTHING IS MARKED:
/// the mark does not pass to the row that took its place, in its own list
/// or in the other. A key pressed twice would else take, receive or
/// forget the neighbour. The same holds for a row that is not gone at
/// all, only no longer shown: one past a list's first page, which `m`
/// brought, after a read that shows the first page again. The place the
/// row had is given, as the number it has on the screen now.
fn mark_after(ui: &Ui, was: Marked) -> After {
    let kept = |same: Option<usize>, place: usize| match same {
        Some(same) => After::Same(same),
        None => After::Gone(place),
    };
    match was {
        Marked::Deposit(token, place) => {
            kept(ui.deposits.iter().position(|row| row.token == token), place)
        }
        // (The transfers given stand under the deposits.)
        Marked::Transfer(chain, seq, place) => kept(
            waiting_rows(ui)
                .iter()
                .position(|row| row.seq == seq && row.from_chain == chain)
                .map(|same| before_links(ui) + same),
            before_links(ui) + place,
        ),
        Marked::Wrapped(token, place) => kept(
            ui.holdings
                .wrapped
                .iter()
                .position(|row| row.token == token),
            place,
        ),
        Marked::Sent(chain, seq, place) => kept(
            ui.sent
                .iter()
                .position(|row| row.seq == seq && row.to_chain == chain),
            place,
        ),
        Marked::Nothing => After::NoRow,
    }
}

/// A link's three parts: the sending chain, the number, the body (which
/// may be missing). `/receive?from=<chain>&n=<seq>&body=<body>`, with or
/// without what comes before the `?`.
pub fn link_parts(link: &str) -> Option<(String, u64, String)> {
    let query = link.trim().rsplit('?').next()?.split('#').next()?;
    let part = |name: &str| {
        query.split('&').find_map(|pair| {
            pair.strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('='))
        })
    };
    Some((
        part("from")?.to_string(),
        part("n")?.parse().ok()?,
        part("body").unwrap_or_default().to_string(),
    ))
}

fn redraw() {
    with(|ui| {
        let Some(mut screen) = ui.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let area = frame.area();
            let mut lines: Vec<Line<'static>> = Vec::new();
            let mut hits: Vec<(usize, String)> = Vec::new();
            let mut cursor = None;
            let row_style = |selected: bool| if selected { bold } else { Style::new() };
            let mark = |selected: bool| if selected { "▸" } else { " " };
            // A SENTENCE OF THE VIEW'S, laid out by the screen's width:
            // none is cut off on a narrow terminal.
            let width = (area.width as usize).saturating_sub(4).max(20);
            let note = |lines: &mut Vec<Line<'static>>, text: &str, style: Style| {
                for line in wrapped(text, width) {
                    lines.push(Line::styled(format!("  {line}"), style));
                }
            };
            let warn = Style::new().fg(Color::Yellow);
            // WHAT THE VIEW SAYS stands UNDER THE SCREEN'S HEADING, before
            // its rows, as the line of a list that goes on does: the view
            // does not scroll, and under a page of rows nobody would see
            // it. Where nothing is said, it takes no line. (While a link
            // or an address is typed the screen's heading is the field's.)
            let colour = if ui.failed { Color::LightRed } else { Color::Green };
            let said = |lines: &mut Vec<Line<'static>>| {
                if !ui.message.is_empty() {
                    note(lines, &ui.message, Style::new().fg(colour));
                }
            };
            match &ui.mode {
                Mode::Menu => {
                    lines.push(Line::styled("Bridge", head));
                    note(&mut lines, "Send tokens to someone on another network.", dim);
                    said(&mut lines);
                    lines.push(Line::from(""));
                    // (`more`: the list goes on. The rows shown are counted, and it says there are more; where no
                    // row came it says that, never "0 or more".)
                    let count = |n: usize, more: bool, one: &str, many: &str| match (ui.loaded, n, more) {
                        (false, _, _) | (_, 0, false) => String::new(),
                        (_, 0, true) => NONE_SO_FAR_COUNT.to_string(),
                        (_, n, true) => format!("{n} or more {many}"),
                        (_, 1, false) => format!("1 {one}"),
                        (_, n, false) => format!("{n} {many}"),
                    };
                    // (The transfers sent and given are the first of each list, as many as one read brings: where
                    // more follow, their counts say "or more" too, and never a number that is only the page's size.)
                    let given = match (ui.loaded, ui.waiting.len(), ui.more_waiting) {
                        (false, _, _) | (_, 0, _) => String::new(),
                        (_, n, true) => format!("{n} or more you were given"),
                        (_, n, false) => format!("{n} you were given"),
                    };
                    // A ROW OF THE MENU IS LAID OUT BY THE SCREEN'S WIDTH: its key and its name, then what is said
                    // of its list. What does not fit after the name stands on a line of its own under it, and a
                    // click there is the row's key too. Nothing is cut on a screen of 56 columns or more: a name is not
                    // broken, and the longest, the fourth row's, makes a line of 55 characters.
                    let mut row = |key: &str, name: &str, said: [String; 2]| {
                        let mut line = format!("  {key}   {name}");
                        for part in said.iter().filter(|part| !part.is_empty()) {
                            if line.chars().count() + 3 + part.chars().count() < area.width as usize {
                                line = format!("{line}   {part}");
                            } else {
                                hits.push((lines.len(), key.to_string()));
                                lines.push(Line::styled(std::mem::replace(&mut line, format!("      {part}")), bold));
                            }
                        }
                        hits.push((lines.len(), key.to_string()));
                        lines.push(Line::styled(line, bold));
                    };
                    row("w", "Received, not yet in your balance", [count(ui.deposits.len(), ui.more_deposits.is_some(), "to take", "to take"), given]);
                    row("s", "Send to another network", Default::default());
                    row("o", "On its way", [count(ui.sent.len(), ui.more_sent.is_some(), "transfer you sent", "transfers you sent"), String::new()]);
                    row("h", "Tokens from other networks, and what is held here", [count(ui.holdings.wrapped.len(), ui.holdings.more.is_some(), "token", "tokens"), String::new()]);
                    if ui.loaded && !ui.signed_in {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Sign in to send, and to receive what waits for you.", dim));
                    }
                }
                Mode::Send { fields, focus, seen } => {
                    lines.push(Line::styled("Send to another network", head));
                    said(&mut lines);
                    lines.push(Line::from(""));
                    let first = lines.len();
                    for (i, label) in LABELS.iter().enumerate() {
                        lines.push(Line::from(format!("  {label:<28}{}", fields[i])));
                    }
                    cursor = Some((30 + fields[*focus].chars().count() as u16, (first + *focus) as u16));
                    // WHERE ENTER SENDS WITHOUT ANOTHER LOOK, THE FORM SAYS TO WHAT: the network that was shown, while
                    // To names it. The view's line named it first, and gives way to whatever is said next (a refusal
                    // of the send, a read that failed); Enter stays armed meanwhile, and this line stays with it.
                    if let Some(seen) = seen.as_ref().filter(|seen| seen.provider == network_of(&fields[TO])) {
                        note(&mut lines, &format!("Enter sends to the network shown to you: {}.", chain_words(Some(seen), &seen.chain)), Style::new());
                    }
                    lines.push(Line::from(""));
                    for text in [
                        "Token: its name or its number. To: name@network, as in bob@closed.localhost.",
                        "Your tokens are held here, and the receiver gets the same amount on the other network. It can be sent back at any time.",
                        "If it does not arrive in the days you give it (1 to 22) you can take it back.",
                        "Enter sends. The first time you send to a network it is shown to you first; Enter again sends to it.",
                    ] {
                        note(&mut lines, text, dim);
                    }
                }
                Mode::Sent(selected) => {
                    lines.push(Line::styled("On its way", head));
                    said(&mut lines);
                    // (And that the transfer just sent is not among those listed: with ITS LINK, which the receipt
                    // had and no row is there to show.)
                    if let Some(not) = &ui.not_listed {
                        note(&mut lines, &sent_not_listed(not.seq, &not.network), Style::new().fg(Color::Green));
                        if !not.link.is_empty() {
                            note(&mut lines, ITS_LINK, Style::new().fg(Color::Green));
                            let letters: Vec<char> = not.link.chars().collect();
                            for part in letters.chunks((area.width as usize).max(1)) {
                                lines.push(Line::from(part.iter().collect::<String>()));
                            }
                            lines.push(Line::from(""));
                        }
                    }
                    // (Where older ones follow: the line of a list that goes on, as on the first screen.)
                    if ui.more_sent.is_some() {
                        goes_on_line(&mut lines, &mut hits, ui.sent.len(), &ui.press_sent, true, width);
                    } else if ui.sent.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  Nothing you sent from this device is on its way." } else { "  …" }, dim));
                    }
                    for (i, row) in ui.sent.iter().enumerate() {
                        let what = format!("{} {} {} to {}   number {}", mark(i == *selected), row.amount, row.token_name, row.receiver, row.seq);
                        // A NUMBER IS SHOWN WITH ITS NETWORK: it counts the transfers to one network, so two rows may show
                        // the same number. On the row, by the address this device reaches that network at (what the person
                        // typed after the @ to send there): "number 3 to example.org". Where it knows none, or the row
                        // would be wider than the screen, on a line under the row, as the other lists name theirs.
                        let address = ui.chains.iter().find(|seen| seen.chain == row.to_chain).map(|seen| seen.provider.as_str()).filter(|address| !address.is_empty());
                        let whole = address.map(|address| format!("{what} to {address}")).filter(|whole| whole.chars().count() <= area.width as usize);
                        hits.push((lines.len(), format!("row:{i}")));
                        match whole {
                            Some(whole) => lines.push(Line::styled(whole, row_style(i == *selected))),
                            None => {
                                lines.push(Line::styled(what, row_style(i == *selected)));
                                for line in wrapped(&format!("To: {}", chain_of_ui(ui, &row.to_chain)), width.saturating_sub(2)) {
                                    hits.push((lines.len(), format!("row:{i}")));
                                    lines.push(Line::styled(format!("    {line}"), dim));
                                }
                            }
                        }
                    }
                    if let Some(row) = ui.sent.get(*selected) {
                        lines.push(Line::from(""));
                        lines.push(Line::styled(format!("{} {} to {}", row.amount, row.token_name, row.receiver), head));
                        note(&mut lines, &format!("To: {}", chain_of_ui(ui, &row.to_chain)), dim);
                        let first = if row.locked { "Held here" } else { "On its way home from here" };
                        let sent = matches!(row.state.as_str(), state::SENT | state::CAN_TAKE_BACK | state::TAKEN_BACK);
                        lines.push(Line::from(format!("  (1) {first:<44}{:>22}", if sent { "done" } else { "not known" })));
                        let there = match row.state.as_str() {
                            state::CAN_TAKE_BACK | state::TAKEN_BACK => "not received in time",
                            _ => "not known here",
                        };
                        lines.push(Line::from(format!("  (2) {:<44}{:>22}", "Arrived on the other network".to_string(), there)));
                        match row.state.as_str() {
                            state::SENT if row.arrived && !row.arrived_by.is_empty() => {
                                note(&mut lines, &format!("Delivered on the other network by {}, as its page reported.", row.arrived_by), Style::new())
                            }
                            state::SENT if row.arrived => note(&mut lines, "Arrived on the other network, as its page reported.", Style::new()),
                            state::SENT => note(&mut lines, "On its way. It arrives when it is opened on the other network.", Style::new()),
                            state::CAN_TAKE_BACK if row.has_body => note(&mut lines, "It did not arrive in time and was cancelled there. t takes it back.", warn),
                            state::CAN_TAKE_BACK => note(&mut lines, "It did not arrive in time and was cancelled there. To take it back you need the device it was sent from.", warn),
                            state::TAKEN_BACK => note(&mut lines, "It did not arrive in time, and you took it back.", Style::new()),
                            state::NOT_SENT => note(&mut lines, "Not shown as sent yet. r reads again.", dim),
                            _ => note(&mut lines, &format!("Whether it was sent could not be read: {}", row.problem), warn),
                        }
                        if row.state == state::SENT {
                            lines.push(Line::from(""));
                            note(&mut lines, "Anyone can receive it on the other network with this link, until then. Keep the link: without it the transfer can be neither received nor taken back.", dim);
                            let letters: Vec<char> = row.link.chars().collect();
                            for part in letters.chunks((area.width as usize).max(1)) {
                                lines.push(Line::from(part.iter().collect::<String>()));
                            }
                        }
                    }
                }
                Mode::Waiting(_) | Mode::Link { .. } | Mode::Provider { .. } => {
                    let selected = match &ui.mode {
                        Mode::Waiting(selected) => Some(*selected),
                        _ => None,
                    };
                    // THE FIELD THAT IS TYPED INTO STANDS FIRST ON ITS SCREEN, under its own heading, and what the view
                    // says stands under that heading while it is open. The view does not scroll, and the lists take
                    // more lines than a screen has: under them the field was typed into below the screen, unseen.
                    if let Mode::Link { text, .. } = &ui.mode {
                        lines.push(Line::styled("Open a transfer by its link", head));
                        said(&mut lines);
                        lines.push(Line::from(format!("  Link   {text}")));
                        cursor = Some((9 + text.chars().count() as u16, (lines.len() - 1) as u16));
                        lines.push(Line::from(""));
                    }
                    if let Mode::Provider { chain, root, .. } = &ui.mode {
                        lines.push(Line::styled("Where that network is", head));
                        said(&mut lines);
                        note(&mut lines, &format!("Chain: {}", chain_of_ui(ui, chain)), dim);
                        note(&mut lines, "Where each other network is found. It is filled in when you send to one by its address; p changes it.", dim);
                        lines.push(Line::from(format!("  Root host   {root}")));
                        cursor = Some((14 + root.chars().count() as u16, (lines.len() - 1) as u16));
                        lines.push(Line::from(""));
                    }
                    // THEN what arrived: it is here, and one press takes it.
                    lines.push(Line::styled("Received, not yet in your balance", head));
                    if selected.is_some() {
                        said(&mut lines);
                    }
                    // WHERE THE LIST GOES ON it says so, and names the key that brings the next rows: UNDER THE HEADING,
                    // BEFORE THE ROWS (the view does not scroll: under a page of rows nobody would see it), and so in
                    // the place of "Nothing." where no row came (never "Nothing." while more may follow). The same
                    // line says what became of the last press for more.
                    if ui.more_deposits.is_some() {
                        goes_on_line(&mut lines, &mut hits, ui.deposits.len(), &ui.press_deposits, selected.is_some(), width);
                    } else if ui.deposits.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  Nothing." } else { "  …" }, dim));
                    }
                    for (i, deposit) in ui.deposits.iter().enumerate() {
                        hits.push((lines.len(), format!("row:{i}")));
                        lines.push(Line::styled(format!("{} {} {}   Enter take into balance", mark(selected == Some(i)), deposit.amount, deposit.token_name), row_style(selected == Some(i))));
                    }
                    lines.push(Line::from(""));
                    // Then the transfers the person was given: what the
                    // link's body says, and how far the relay app says it is.
                    lines.push(Line::styled("Waiting for you", head));
                    let rows = waiting_rows(ui);
                    if rows.is_empty() {
                        lines.push(Line::styled("  No transfer you were given is waiting. l opens one by its link.", dim));
                    }
                    for (i, row) in rows.iter().enumerate() {
                        let at = before_links(ui) + i;
                        hits.push((lines.len(), format!("row:{at}")));
                        let what = waiting_what(row).map(|what| format!("{what}   ")).unwrap_or_default();
                        lines.push(Line::styled(format!("{} {what}number {}", mark(selected == Some(at)), row.seq), row_style(selected == Some(at))));
                        for line in wrapped(&format!("From: {}", chain_of_ui(ui, &row.from_chain)), width.saturating_sub(2)) {
                            lines.push(Line::styled(format!("    {line}"), dim));
                        }
                        // Below the row, laid out by the screen's width.
                        let state = if row.refused.is_empty() { waiting_state(row) } else { format!("The bridge would refuse it: {}.", row.refused) };
                        for text in waiting_about(row).into_iter().chain([state.as_str()]) {
                            for line in wrapped(text, width.saturating_sub(2)) {
                                lines.push(Line::styled(format!("    {line}"), dim));
                            }
                        }
                    }
                    note(&mut lines, "Enter receives one, in two steps: it is received here, then taken into your balance.", dim);
                }
                Mode::Holdings(selected) => {
                    lines.push(Line::styled("Tokens from other networks", head));
                    said(&mut lines);
                    // (Where the list goes on: as on the first screen.)
                    if ui.holdings.more.is_some() {
                        goes_on_line(&mut lines, &mut hits, ui.holdings.wrapped.len(), &ui.holdings.press, true, width);
                    } else if ui.holdings.wrapped.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  None: no token of another network has arrived here." } else { "  …" }, dim));
                    }
                    for (i, token) in ui.holdings.wrapped.iter().enumerate() {
                        hits.push((lines.len(), format!("row:{i}")));
                        lines.push(Line::styled(
                            format!("{} {:<20} token {} at home   b send back", mark(i == *selected), token.token_name, token.home_token),
                            row_style(i == *selected),
                        ));
                        for line in wrapped(&format!("Home: {}", chain_of_ui(ui, &token.home_chain)), width.saturating_sub(2)) {
                            lines.push(Line::styled(format!("    {line}"), dim));
                        }
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::styled("Held here for other networks", head));
                    if ui.holdings.locked.is_empty() {
                        lines.push(Line::styled("  Nothing you sent is held here.", dim));
                    }
                    for locked in &ui.holdings.locked {
                        lines.push(Line::from(format!("  {:<20} {}", locked.token_name, locked.amount)));
                        for line in wrapped(&format!("For: {}", chain_of_ui(ui, &locked.chain)), width.saturating_sub(2)) {
                            lines.push(Line::styled(format!("    {line}"), dim));
                        }
                    }
                }
            }
            for (line, key) in hits {
                if (line as u16) < area.height {
                    term::hit(Rect::new(area.x, area.y + line as u16, area.width, 1), key);
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x, area.y + y));
                }
            }
        });
        ui.screen = Some(screen);
    });
    show_hint(false);
}

fn say(result: Result<String>) {
    with(|ui| match result {
        Ok(text) => {
            ui.message = text;
            ui.failed = false;
        }
        Err(error) => {
            ui.message = match error.kind() {
                kind::NOT_SIGNED_IN => {
                    "Sign in to send, and to receive what waits for you.".to_string()
                }
                _ => error.text().to_string(),
            };
            ui.failed = true;
        }
    });
    redraw();
}

/// Everything shown, read again. One read in flight; the newest wins.
async fn load() -> Result<()> {
    let watcher = READ.with(Watcher::clone);
    watcher
        .run(|| async {
            // (This read begins after a link was kept, or a transfer
            // sent, if one is wanted: it is the one that ends the want.)
            with(|ui| {
                if let Some(wanted) = &mut ui.wanted {
                    wanted.asked = true;
                }
                if let Some(wanted) = &mut ui.wanted_sent {
                    wanted.asked = true;
                }
            });
            // What is here for anybody; then the signed-in account's own.
            let holdings = plugin().holdings(Page::first(LISTED)).await?;
            let own = async {
                let sent = plugin().sent(Page::first(PAGE)).await?;
                let waiting = plugin().waiting(Page::first(PAGE)).await?;
                let deposits = plugin().deposits(Page::first(LISTED)).await?;
                let chains = plugin().chains().await?;
                Ok::<_, pcp::Error>((sent, waiting, deposits, chains))
            };
            let own = match own.await {
                Ok(own) => Some(own),
                Err(error) if error.kind() == kind::NOT_SIGNED_IN => None,
                Err(error) => return Err(error),
            };
            // (Whether each list goes on is kept with its rows.)
            let more_wrapped = next_of(&holdings.wrapped.page_info);
            let more_deposits = own
                .as_ref()
                .and_then(|(_, _, deposits, _)| next_of(&deposits.page_info));
            let more_sent = own
                .as_ref()
                .and_then(|(sent, _, _, _)| next_of(&sent.page_info));
            with(|ui| {
                // (What the mark is on, before the lists are replaced.)
                let was = marked(ui);
                let wanted = ui.wanted.take();
                ui.loaded = true;
                ui.reads += 1;
                // (Each list from its start: nothing is said of a press for more of the list as it was.)
                ui.holdings = Held {
                    wrapped: holdings.wrapped.edges.into_iter().map(|e| e.node).collect(),
                    more: more_wrapped,
                    press: Press::Rest,
                    locked: holdings.locked,
                };
                ui.more_deposits = more_deposits;
                ui.press_deposits = Press::Rest;
                ui.more_sent = more_sent;
                ui.press_sent = Press::Rest;
                ui.signed_in = own.is_some();
                // (Whether more transfers given follow the first of them.)
                ui.more_waiting = own
                    .as_ref()
                    .is_some_and(|own| own.1.page_info.has_next_page);
                let (sent, waiting, deposits, chains) = own
                    .map(|(s, w, d, c)| (s.edges, w.edges, d.edges, c))
                    .unwrap_or((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
                ui.chains = chains;
                ui.sent = sent.into_iter().map(|e| e.node).collect();
                ui.waiting = waiting.into_iter().map(|e| e.node).collect();
                ui.deposits = deposits.into_iter().map(|e| e.node).collect();
                if ui.signed_in {
                    ui.shown = None;
                }
                // THE MARK STAYS WITH ITS ROW, by what the row is
                // (`mark_after`). A read shows the first page of each
                // list again, and a take, a receive or a forget takes a
                // row away (a cancel does not: the row stays, as
                // cancelled): held to its number, the mark would stand
                // on another row, and Enter would act on that one.
                // WHERE ITS ROW IS GONE NOTHING IS MARKED, and the place
                // is kept for ↑ and ↓. Where it was on no row, it is held
                // within the rows as before (and where nothing is marked,
                // nothing is). So a screen opened with no row, before the
                // first read is in or with nothing on it, has its first
                // row marked when rows come, as a screen opened on rows.
                let after = mark_after(ui, was);
                let rows = match &ui.mode {
                    Mode::Sent(_) => ui.sent.len(),
                    Mode::Holdings(_) => ui.holdings.wrapped.len(),
                    _ => waiting_rows(ui).len() + before_links(ui),
                };
                let within = |selected: usize| selected.min(rows.saturating_sub(1));
                match &mut ui.mode {
                    Mode::Sent(selected)
                    | Mode::Waiting(selected)
                    | Mode::Link { back: selected, .. }
                    | Mode::Provider { back: selected, .. }
                    | Mode::Holdings(selected) => match after {
                        After::Same(same) => *selected = same,
                        After::Gone(place) => {
                            *selected = NO_ROW;
                            ui.gone = Some(place);
                        }
                        After::NoRow if *selected == NO_ROW => {}
                        After::NoRow => *selected = within(*selected),
                    },
                    _ => {}
                }
                // A TRANSFER JUST OPENED BY ITS LINK IS MARKED BY WHAT IT
                // IS, by the read that shows it. Only while nothing is
                // marked: a row the person marked meanwhile keeps the
                // mark, and Enter acts on that row.
                // THE WANT ENDS WITH THE FIRST READ THAT BEGAN AFTER THE
                // LINK WAS KEPT. Where that read does not show the
                // transfer (it is not among those listed), nothing is
                // marked and the view says so: a later read that happens
                // to show it marks nothing, whatever the person is doing
                // by then. A read that was out when the link was kept,
                // and does not show it, leaves it wanted.
                // (No row was marked before this read either: a mark
                // this read found gone is not "nothing marked".)
                let unmarked = after == After::NoRow;
                let nothing = unmarked && matches!(ui.mode, Mode::Waiting(NO_ROW));
                if let Some(wanted) = wanted {
                    let shown = ui
                        .waiting
                        .iter()
                        .position(|row| row.seq == wanted.seq && row.from_chain == wanted.chain);
                    // (The first screen, also with one of its fields open.)
                    let listed = matches!(
                        ui.mode,
                        Mode::Waiting(_) | Mode::Link { .. } | Mode::Provider { .. }
                    );
                    match shown {
                        Some(place) if nothing => ui.mode = Mode::Waiting(before_links(ui) + place),
                        Some(_) => {}
                        None if wanted.asked && listed => {
                            ui.message = KEPT_NOT_LISTED.to_string();
                            ui.failed = false;
                        }
                        None if wanted.asked => {}
                        None => ui.wanted = Some(wanted),
                    }
                }
                // A TRANSFER JUST SENT IS MARKED THE SAME WAY on the
                // screen of what is on its way: by what names it, by the
                // read that shows it, only while nothing is marked there;
                // and it is wanted until the first read that began after
                // the send is in. Where that read does not show it, that
                // screen says so, as the first screen does of a link.
                if let Some(wanted) = ui.wanted_sent.take() {
                    let shown = ui
                        .sent
                        .iter()
                        .position(|row| row.seq == wanted.seq && row.to_chain == wanted.chain);
                    // WHAT THE VIEW SAID AFTER THE SEND, if that line
                    // still stands, is said on by the read that tells:
                    // WHERE THE TRANSFER IS FINISHED (on the bridge's
                    // page, which lists what this device kept, as this
                    // view does) only by a read that lists it; and where
                    // the first read that began after the send does not
                    // list it, and another screen is shown, where its
                    // link is.
                    let stands = |ui: &Ui, said: &str| !ui.failed && ui.message == said;
                    match (&wanted.said, shown) {
                        (Some((said, Some(then))), Some(_)) if stands(ui, said) => {
                            ui.message = then.clone()
                        }
                        (Some((said, _)), None)
                            if wanted.asked
                                && !wanted.link.is_empty()
                                && !matches!(ui.mode, Mode::Sent(_))
                                && stands(ui, said) =>
                        {
                            ui.message = format!("{said} {LINK_THERE}")
                        }
                        _ => {}
                    }
                    match shown {
                        Some(place) if unmarked && matches!(ui.mode, Mode::Sent(NO_ROW)) => {
                            // (Only on the screen that was opened for
                            // it: not one the person opened since.)
                            if wanted.mark {
                                ui.mode = Mode::Sent(place)
                            }
                        }
                        Some(_) => {}
                        None if !wanted.asked => ui.wanted_sent = Some(wanted),
                        // (Said on that screen, with the transfer's
                        // link, until that screen is left.)
                        None => {
                            ui.not_listed = Some(NotListed {
                                chain: wanted.chain,
                                seq: wanted.seq,
                                network: wanted.network,
                                link: wanted.link,
                            })
                        }
                    }
                }
            });
            // DRAWN AT THE END OF EACH READ, not only when the last of
            // them is in: where another read follows this one (the
            // plugin's word came while it was out), the keys act on these
            // lists already, and the screen has to show the same.
            redraw();
            Ok(())
        })
        .await
}

async fn reload() {
    if let Err(error) = load().await {
        say(Err(error));
    }
    redraw();
}

/// A list the view reads by pages, and `m` brings more of.
#[derive(Clone, Copy)]
enum List {
    /// What is received and not yet in the balance.
    Deposits,
    /// The tokens from other networks.
    Wrapped,
    /// The transfers sent, the newest first: more of them are older.
    Sent,
}

/// The next page of one of these lists, as it came.
enum Came {
    Deposits(pcp::Connection<api::Deposit>),
    Wrapped(pcp::Connection<api::WrappedToken>),
    Sent(pcp::Connection<api::Progress>),
}

/// THE NEXT ROWS of a list, when the person asks for more (`m`): one
/// call, for the page after the last one read, and its rows go under
/// those shown. ONE CALL AT A TIME for a list: while one is out the
/// list's line says so, and a press asks nothing. What became of the
/// press is said on that line (`Press`): that it brought no row where
/// more still follow, or why it failed; the rows stay as they were, and
/// the key works again. Where the list has ended, nothing is asked.
async fn more(list: List) {
    let asked = with(|ui| {
        let reads = ui.reads;
        let (more, press) = match list {
            List::Deposits => (&ui.more_deposits, &mut ui.press_deposits),
            List::Wrapped => (&ui.holdings.more, &mut ui.holdings.press),
            List::Sent => (&ui.more_sent, &mut ui.press_sent),
        };
        if *press == Press::Out {
            return None;
        }
        let after = more.clone()?;
        *press = Press::Out;
        Some((after, reads))
    });
    let Some((after, reads)) = asked else {
        return;
    };
    // (The list's line says the call is out while it is.)
    redraw();
    let page = Page::after(LISTED, after.as_str());
    let came = match list {
        List::Deposits => plugin().deposits(page).await.map(Came::Deposits),
        // (What is locked came with the first page.)
        List::Wrapped => plugin()
            .holdings(page)
            .await
            .map(|here| Came::Wrapped(here.wrapped)),
        // (The transfers before these, a screen's worth as the first.)
        List::Sent => plugin()
            .sent(Page::after(PAGE, after.as_str()))
            .await
            .map(Came::Sent),
    };
    with(|ui| {
        // AN ANSWER THAT COMES BACK AFTER EVERYTHING WAS READ AGAIN belongs
        // to the list as it was: it is dropped, rows and failure alike,
        // and the list's line stays what the read (or a press after it)
        // made it.
        if ui.reads != reads {
            return;
        }
        // (A press that brought no row, where more still follow, says so.)
        let brought = |added: usize, goes_on: bool| match added == 0 && goes_on {
            true => Press::NoRow,
            false => Press::Rest,
        };
        match came {
            Ok(Came::Deposits(next)) => {
                let before = ui.deposits.len();
                ui.more_deposits = next_of(&next.page_info);
                ui.deposits.extend(next.edges.into_iter().map(|e| e.node));
                // (The transfers given are listed under the deposits:
                // one of them that is marked stays marked, also while a
                // link or a network's address is typed and the mark is
                // the one the screen goes back to. Where no row is
                // marked, none is.)
                let added = ui.deposits.len() - before;
                let given = waiting_rows(ui).len();
                if let Mode::Waiting(selected)
                | Mode::Link { back: selected, .. }
                | Mode::Provider { back: selected, .. } = &mut ui.mode
                {
                    if selected
                        .checked_sub(before)
                        .is_some_and(|place| place < given)
                    {
                        *selected += added;
                    }
                }
                ui.press_deposits = brought(added, ui.more_deposits.is_some());
            }
            Ok(Came::Wrapped(next)) => {
                let added = next.edges.len();
                ui.holdings.more = next_of(&next.page_info);
                ui.holdings
                    .wrapped
                    .extend(next.edges.into_iter().map(|e| e.node));
                ui.holdings.press = brought(added, ui.holdings.more.is_some());
            }
            // (Older ones, under those shown: no row changes its place.)
            Ok(Came::Sent(next)) => {
                let added = next.edges.len();
                ui.more_sent = next_of(&next.page_info);
                ui.sent.extend(next.edges.into_iter().map(|e| e.node));
                ui.press_sent = brought(added, ui.more_sent.is_some());
            }
            Err(error) => {
                let failed = Press::Failed(error.text().to_string());
                match list {
                    List::Deposits => ui.press_deposits = failed,
                    List::Wrapped => ui.holdings.press = failed,
                    List::Sent => ui.press_sent = failed,
                }
            }
        }
    });
}

/// A key typed into a line of text. False: it was not one for the text.
fn typed(text: &mut String, key: &Key) -> bool {
    match key.code.as_str() {
        "Backspace" => {
            text.pop();
            true
        }
        c if c.chars().count() == 1 && !key.ctrl => {
            text.push_str(c);
            true
        }
        _ => false,
    }
}

/// A row chosen with the keys or by a click. Where no row is marked
/// (`selected` is no row's number) because its row went away, and the
/// place it had is known (`gone`), ↓ marks the row that is at that place
/// now and ↑ the one before it. Where no place is known, ↑ marks the
/// screen's last row and ↓ its first.
fn moved(code: &str, selected: usize, rows: usize, gone: Option<usize>) -> Option<usize> {
    let last = rows.saturating_sub(1);
    match code {
        "Up" | "k" if selected >= rows => {
            Some(gone.map_or(last, |place| place.saturating_sub(1).min(last)))
        }
        "Down" | "j" if selected >= rows => Some(gone.map_or(0, |place| place.min(last))),
        "Up" | "k" => Some(selected.saturating_sub(1)),
        "Down" | "j" => Some((selected + 1).min(last)),
        row if row.starts_with("row:") => row[4..].parse::<usize>().ok().map(|row| row.min(last)),
        _ => None,
    }
}

/// One of the four screens, by its letter.
fn screen_of(code: &str) -> Option<Mode> {
    match code {
        "s" => Some(new_form()),
        "o" => Some(Mode::Sent(0)),
        "w" => Some(Mode::Waiting(0)),
        "h" => Some(Mode::Holdings(0)),
        _ => None,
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
            // (The first drawing told the client the menu's keys.)
            let menu = entered();
            reload().await;
            // What arrived for the signed-in account is what they came
            // for. (Where they left the menu while this read was out, the
            // screen they chose stays, and so does the menu they came
            // back to: keys typed there are not keys of this one.)
            if with(|ui| ui.signed_in && before_links(ui) > 0 && ui.entered == menu) {
                enter(Mode::Waiting(0));
                redraw();
            }
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        // No other app asks the bridge for anything a person decides.
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        let mode = with(|ui| ui.mode.clone());
        match mode {
            Mode::Menu => match code {
                "Esc" | "q" => term::client().quit(),
                _ => {
                    if let Some(screen) = screen_of(code) {
                        say(Ok(String::new()));
                        enter(screen);
                    }
                }
            },
            Mode::Send {
                mut fields,
                mut focus,
                seen,
            } => match code {
                "Esc" => enter(Mode::Menu),
                "Tab" | "Down" => {
                    focus = (focus + 1) % fields.len();
                    with(|ui| {
                        ui.mode = Mode::Send {
                            fields,
                            focus,
                            seen,
                        }
                    });
                }
                "BackTab" | "Up" => {
                    focus = (focus + fields.len() - 1) % fields.len();
                    with(|ui| {
                        ui.mode = Mode::Send {
                            fields,
                            focus,
                            seen,
                        }
                    });
                }
                "Enter" => {
                    let days = fields[DAYS].trim();
                    let Ok(days) = (if days.is_empty() {
                        Ok(api::DEFAULT_DAYS)
                    } else {
                        days.parse::<u16>()
                    }) else {
                        say(Err(pcp::Error::new(
                            "a transfer is given 1 to 22 days to arrive",
                        )));
                        return Ok(());
                    };
                    let network = network_of(&fields[TO]);
                    // (The form this Enter was pressed on: the answers
                    // below look whether it is still the one shown.)
                    let form = entered();
                    // ONE ENTER OF A FORM AT A TIME. While a call of this
                    // form is out, Enter on it does nothing: a key
                    // pressed twice sends once, and looks at a network
                    // once. (Another form, opened since, is another.)
                    if with(|ui| ui.out.replace(form) == Some(form)) {
                        return Ok(());
                    }
                    // A NETWORK JUST SHOWN to the person, and Enter again: it is kept, and sent to.
                    if let Some(seen) = seen.as_ref().filter(|seen| seen.provider == network) {
                        if let Err(error) = plugin()
                            .use_provider(seen.provider.clone(), seen.chain.clone())
                            .await
                        {
                            say(Err(error));
                            answered(form);
                            return Ok(());
                        }
                    }
                    say(Ok("Sending…".to_string()));
                    let sent = plugin()
                        .send_to(
                            fields[TOKEN].clone(),
                            fields[AMOUNT].clone(),
                            fields[TO].clone(),
                            days,
                            Default::default(),
                        )
                        .await;
                    match sent {
                        Ok(receipt) => {
                            // IT IS ON ITS WAY: its screen opens, and THE
                            // TRANSFER SENT IS MARKED THERE BY WHAT NAMES
                            // IT, by the read that shows it (`load`): not
                            // by a number read off the lists held here.
                            // The plugin says that something changed
                            // before it answers, so a read is out now and
                            // the one asked for here follows it: these
                            // lists are older than the send. And a read
                            // lists what this device kept, the newest
                            // first: a transfer it could not keep is
                            // not there. UNTIL A READ SHOWS IT
                            // NOTHING IS MARKED: never the first row,
                            // whose details and link would stand under
                            // "Sent …" as if they were this transfer's.
                            // (Where the form was left while the call
                            // was out, no screen opens, also not over
                            // another form opened since: it is said.)
                            // (Without a number the receipt names no
                            // transfer: none is wanted, none is marked.)
                            // (No row went away: no place is known
                            // for ↑ and ↓.)
                            // (Where the form was left, the transfer
                            // is wanted all the same, to be told of,
                            // not to be marked: its link is shown with
                            // no row only where a read says that none
                            // lists it. Another transfer wanted by then
                            // stays the one wanted.)
                            let here = entered() == form;
                            with(|ui| {
                                if here || ui.wanted_sent.is_none() {
                                    ui.wanted_sent = receipt.seq.map(|seq| WantedSent {
                                        chain: receipt.to_chain.clone(),
                                        seq,
                                        network: network.clone(),
                                        asked: false,
                                        mark: here,
                                        link: receipt.link.clone(),
                                        said: None,
                                    });
                                }
                            });
                            if here {
                                with(|ui| ui.gone = None);
                                enter(Mode::Sent(NO_ROW));
                            }
                            reload().await;
                            // WITH ITS NUMBER, which its row has too:
                            // where the row is not the one marked, or
                            // not among those listed, the number tells
                            // the person which transfer this was.
                            let sent_words = format!(
                                "Sent {} {} to {}{}",
                                fields[AMOUNT].trim(),
                                // (The token that was sent, by its own label: never the text typed for it.)
                                receipt.token_name,
                                fields[TO].trim(),
                                match receipt.seq {
                                    Some(seq) => format!(", as number {seq}."),
                                    None => NO_NUMBER.to_string(),
                                }
                            );
                            // (Without a number there is nothing to
                            // finish it by, and no place lists it.)
                            let Some(seq) = receipt.seq else {
                                say(Ok(sent_words));
                                answered(form);
                                return Ok(());
                            };
                            let named = |chain: &str, number: u64| {
                                number == seq && chain == receipt.to_chain
                            };
                            say(Ok(format!("{sent_words} Finishing it on {network}…")));
                            // THE CLIENT FINISHES IT ON THE OTHER NETWORK, where it can (the terminal client, as the
                            // person's account there): what it says is shown. Where it says that the transfer ARRIVED,
                            // nothing is received with the link any more, and the view shows it with no row no longer.
                            // A client that cannot (the browser's terminal: one network a page) is told where it is
                            // finished, on the bridge's page: ONLY OF A TRANSFER THAT IS LISTED. That page lists what
                            // this device kept, as this view does: a transfer the device could not keep is not there.
                            let (line, then) = match carried(&network, Some(seq), &receipt.link).await {
                                Some((arrived, said)) => {
                                    if arrived {
                                        with(|ui| {
                                            if let Some(wanted) = ui.wanted_sent.as_mut().filter(|wanted| named(&wanted.chain, wanted.seq)) {
                                                wanted.link.clear();
                                            }
                                            if let Some(not) = ui.not_listed.as_mut().filter(|not| named(&not.chain, not.seq)) {
                                                not.link.clear();
                                            }
                                        });
                                    }
                                    (format!("{sent_words} {said}"), None)
                                }
                                None => (
                                    sent_words.clone(),
                                    Some(format!(
                                        "{sent_words} It is on its way. Finish it on the bridge's page: {}",
                                        page_of(
                                            &term::ask_client()
                                                .identity()
                                                .await
                                                .map(|who| who.network)
                                                .unwrap_or_default(),
                                            ""
                                        )
                                    )),
                                ),
                            };
                            let line = with(|ui| {
                                let listed =
                                    ui.sent.iter().any(|row| named(&row.to_chain, row.seq));
                                match (&mut ui.wanted_sent, &ui.not_listed, then) {
                                    // (Listed: where it is finished is
                                    // said now.)
                                    (_, _, Some(then)) if listed => then,
                                    // (The read that began after the send
                                    // is not in: it says the rest.)
                                    (Some(wanted), _, then) if named(&wanted.chain, wanted.seq) => {
                                        wanted.said = Some((line.clone(), then));
                                        line
                                    }
                                    // (That read is in, and does not list
                                    // it: where its screen is not the one
                                    // shown, where its link is.)
                                    (_, Some(not), _)
                                        if named(&not.chain, not.seq)
                                            && !not.link.is_empty()
                                            && !matches!(ui.mode, Mode::Sent(_)) =>
                                    {
                                        format!("{line} {LINK_THERE}")
                                    }
                                    _ => line,
                                }
                            });
                            say(Ok(line));
                        }
                        // NOT SENT TO BEFORE: the network is shown first (its address, and the name it has confirmed
                        // here); nothing is sent until the person presses Enter again.
                        Err(error) if error.text().starts_with(&format!("{}: ", api::NOT_MET)) => {
                            match plugin().meet(network.clone()).await {
                                // (Where the form was left while the
                                // calls were out, it is not put back,
                                // also not over another form opened
                                // since, and Enter is not asked for. It
                                // is said, in words of THIS press only:
                                // what another form sent meanwhile, or
                                // showed, they say nothing of.)
                                Ok(_) if entered() != form => say(Ok(format!(
                                    "Not sent: you left the form before {network} was shown to you."
                                ))),
                                // WHAT WAS TYPED WHILE THE NETWORK WAS
                                // LOOKED AT IS KEPT. The form is the one
                                // shown now (the arm above): nothing it
                                // held at Enter is put back over it, not
                                // an amount corrected since. It is only
                                // told which network was shown, and that
                                // only where its To still names that
                                // network. Where the address was changed
                                // meanwhile, Enter is not asked for: the
                                // next one looks at the network that
                                // stands there now.
                                Ok(shown) => {
                                    let named = with(|ui| match &mut ui.mode {
                                        Mode::Send { fields, seen, .. }
                                            if network_of(&fields[TO]) == network =>
                                        {
                                            *seen = Some(shown.clone());
                                            true
                                        }
                                        _ => false,
                                    });
                                    say(Ok(match named {
                                        true => format!("You have not sent to {network} before. {}. Check the name, then press Enter again to send.", chain_words(Some(&shown), &shown.chain)),
                                        false => format!("Not sent: the address was changed before {network} was shown to you."),
                                    }));
                                }
                                // THIS CLIENT CANNOT ASK THAT NETWORK ITSELF (a browser page may contact no host the
                                // person has not listed): the bridge's page can, through that network's own window. The
                                // form goes there filled; one press sends.
                                Err(error)
                                    if error.kind() == kind::NOT_ALLOWED
                                        || error.text().starts_with("not-allowed: ") =>
                                {
                                    let here = term::ask_client()
                                        .identity()
                                        .await
                                        .map(|who| who.network)
                                        .unwrap_or_default();
                                    let filled = format!(
                                        "?to={}&token={}&amount={}",
                                        query_value(fields[TO].trim()),
                                        query_value(fields[TOKEN].trim()),
                                        query_value(fields[AMOUNT].trim())
                                    );
                                    say(Ok(format!("You have not sent to {network} before. Send it from the bridge's page, which can show you that network first: {}", page_of(&here, &filled))));
                                }
                                Err(error) => say(Err(error)),
                            }
                        }
                        Err(error) => say(Err(error)),
                    }
                    answered(form);
                }
                _ => {
                    if typed(&mut fields[focus], &key) {
                        // (Another address typed: what was shown is no longer what Enter would send to.)
                        with(|ui| {
                            ui.mode = Mode::Send {
                                fields,
                                focus,
                                seen: if focus == TO { None } else { seen },
                            }
                        });
                    }
                }
            },
            Mode::Sent(selected) => match code {
                "Esc" | "q" => enter(Mode::Menu),
                "r" => reload().await,
                "m" => more(List::Sent).await,
                "t" => {
                    if let Some(row) = with(|ui| ui.sent.get(selected).cloned()) {
                        say(Ok("Taking it back: one transaction…".to_string()));
                        let back = plugin().take_back(row.to_chain.clone(), row.seq).await;
                        reload().await;
                        say(back.map(|receipt| receipt.text));
                    }
                }
                _ => {
                    let (rows, gone) = with(|ui| (ui.sent.len(), ui.gone));
                    if let Some(row) = moved(code, selected, rows, gone) {
                        with(|ui| ui.mode = Mode::Sent(row));
                    } else if let Some(screen) = screen_of(code) {
                        // (What the view said is of the screen that is
                        // left, as on the menu: "Sent …, as number N."
                        // does not stay over the first row of this
                        // screen opened again, marked, with that
                        // transfer's details under it.)
                        say(Ok(String::new()));
                        enter(screen);
                    }
                }
            },
            Mode::Waiting(selected) => {
                let (transfers, deposits) = with(|ui| {
                    (
                        waiting_rows(ui).into_iter().cloned().collect::<Vec<_>>(),
                        ui.deposits.clone(),
                    )
                });
                let first_link = deposits.len();
                let link = selected
                    .checked_sub(first_link)
                    .and_then(|at| transfers.get(at));
                match code {
                    "Esc" | "q" => enter(Mode::Menu),
                    "r" => reload().await,
                    "m" => more(List::Deposits).await,
                    // (The field keeps the mark, for Esc.)
                    "l" => enter(Mode::Link {
                        text: String::new(),
                        back: selected,
                    }),
                    "p" => {
                        if let Some(row) = link {
                            // What is kept now is shown, to be changed.
                            let list = entered();
                            match plugin().provider(row.from_chain.clone()).await {
                                Ok(root) => {
                                    // THE MARK AS IT IS NOW, not as it was
                                    // before the call: a read, or an
                                    // answer to `m`, that landed meanwhile
                                    // has moved it. (Where the screen was
                                    // left meanwhile, also for the same
                                    // screen opened again, no field opens,
                                    // and what is said there stays.)
                                    if let Some(back) = marked_now().filter(|_| entered() == list) {
                                        say(Ok(String::new()));
                                        enter(Mode::Provider {
                                            chain: row.from_chain.clone(),
                                            root,
                                            back,
                                        });
                                    }
                                }
                                Err(error) => say(Err(error)),
                            }
                        }
                    }
                    "f" => {
                        if let Some(row) = link {
                            // A TRANSFER THAT IS ONLY SHOWN (it stands
                            // after those kept) is taken from the screen:
                            // nothing is kept, so nothing is asked and no
                            // read follows. ITS ROW IS GONE, so nothing is
                            // marked, and its place is kept for ↑ and ↓,
                            // as after a read that finds a marked row
                            // gone. (f on another row leaves it shown.)
                            if with(|ui| {
                                let shown = ui.shown.is_some()
                                    && selected == before_links(ui) + ui.waiting.len();
                                if shown {
                                    ui.shown = None;
                                    ui.mode = Mode::Waiting(NO_ROW);
                                    ui.gone = Some(selected);
                                }
                                shown
                            }) {
                                say(Ok(String::new()));
                            } else {
                                let result =
                                    plugin().forget_link(row.from_chain.clone(), row.seq).await;
                                say(result.map(|_| format!("Transfer number {} is no longer shown here. It can still be received by its link.", row.seq)));
                                reload().await;
                            }
                        }
                    }
                    "v" => {
                        if let Some(row) = link {
                            say(Ok("Cancelling it…".to_string()));
                            let voided = plugin().void(row.from_chain.clone(), row.seq).await;
                            reload().await;
                            say(voided.map(|_| "Cancelled. The network it came from is told, and its sender can then take it back there.".to_string()));
                        }
                    }
                    "Enter" => {
                        if let Some(deposit) = deposits.get(selected) {
                            say(Ok("Taking it into your balance…".to_string()));
                            let taken = plugin().take(deposit.token).await;
                            reload().await;
                            say(taken.map(|receipt| receipt.text));
                        } else if let Some(row) = link {
                            // ONE press: the plugin sends both transactions.
                            // (The body is the one kept with the link.)
                            say(Ok("Receiving…".to_string()));
                            let received = plugin()
                                .receive(row.from_chain.clone(), row.seq, String::new())
                                .await;
                            reload().await;
                            say(received.map(|received| received.text));
                        }
                    }
                    _ => {
                        let gone = with(|ui| ui.gone);
                        if let Some(row) = moved(code, selected, transfers.len() + first_link, gone)
                        {
                            with(|ui| ui.mode = Mode::Waiting(row));
                        } else if let Some(screen) = screen_of(code) {
                            say(Ok(String::new()));
                            enter(screen);
                        }
                    }
                }
            }
            Mode::Link { mut text, back } => match code {
                // (Back on the row that was marked when the field opened,
                // where that row is NOW; on none where none was, or where
                // it went away meanwhile. Never on the first row by
                // itself, which Enter would take or receive.)
                "Esc" => enter(Mode::Waiting(back)),
                "Enter" => {
                    let Some((chain, seq, body)) = link_parts(&text) else {
                        say(Err(pcp::Error::new("that is not a transfer's link: paste the whole link the sender gave you")));
                        return Ok(());
                    };
                    // Kept for the signed-in account; shown to anybody.
                    let field = entered();
                    let opened = match plugin().add_link(chain.clone(), seq, body.clone()).await {
                        Err(error) if error.kind() == kind::NOT_SIGNED_IN => plugin()
                            .transfer(chain, seq, body)
                            .await
                            .map(|shown| (shown, false)),
                        other => other.map(|kept| (kept, true)),
                    };
                    // WHERE THE FIELD WAS LEFT WHILE THE CALL WAS OUT (it
                    // asks the other network, and can be slow), NO SCREEN
                    // OPENS and no mark is set: the keys typed since are
                    // keys of the screen the person is on, or of another
                    // field they opened since. The link is kept all the
                    // same, and the lists are read again.
                    let there = entered() == field;
                    match opened {
                        // (That it is kept is said wherever the person
                        // is, as that a transfer was sent is.)
                        Ok((_, true)) if !there => {
                            say(Ok("The link is kept.".to_string()));
                            reload().await;
                        }
                        // (Shown under the transfers listed, not kept.)
                        Ok((transfer, false)) if !there => with(|ui| ui.shown = Some(transfer)),
                        Ok((transfer, kept)) => {
                            if kept {
                                // THE MARK IS SET BY WHAT THE NEW TRANSFER
                                // IS, not by a number: the read that shows
                                // it marks it (`load`). The lists held here
                                // may be older than the link (a read is
                                // out, and the one asked for here follows
                                // it), and a read lists the first PAGE of
                                // the transfers, which may not hold it.
                                // UNTIL A READ SHOWS IT NOTHING IS MARKED:
                                // never the first row, which Enter would
                                // take or receive. (No row went away: no
                                // place is known for ↑ and ↓.)
                                with(|ui| {
                                    ui.wanted = Some(Wanted {
                                        chain: transfer.from_chain.clone(),
                                        seq: transfer.seq,
                                        asked: false,
                                    });
                                    ui.gone = None;
                                });
                                // (The view's line is emptied BEFORE the
                                // read: what the read says, that it
                                // failed or that the transfer is not
                                // among those listed, stays.)
                                say(Ok(String::new()));
                                enter(Mode::Waiting(NO_ROW));
                                reload().await;
                            } else {
                                // (Shown under the transfers listed, and
                                // marked there: by where it is, not as
                                // the screen's first row.)
                                let at = with(|ui| {
                                    ui.shown = Some(transfer);
                                    before_links(ui) + ui.waiting.len()
                                });
                                enter(Mode::Waiting(at));
                                say(Ok("Sign in to keep it in this list, and to receive it."
                                    .to_string()));
                            }
                        }
                        Err(error) => say(Err(error)),
                    }
                }
                _ => {
                    if typed(&mut text, &key) {
                        with(|ui| ui.mode = Mode::Link { text, back });
                    }
                }
            },
            Mode::Provider {
                chain,
                mut root,
                back,
            } => match code {
                // (Back on the transfer it was opened from.)
                "Esc" => enter(Mode::Waiting(back)),
                "Enter" => {
                    let field = entered();
                    let kept = plugin().set_provider(chain.clone(), root.clone()).await;
                    if kept.is_ok() {
                        // (Back on the transfer it was opened from,
                        // where the mark is NOW: a read that landed
                        // during the call has moved it. Where the field
                        // was left meanwhile, the screen stays as the
                        // person has it, also a field opened since.)
                        if let Some(back) = marked_now().filter(|_| entered() == field) {
                            enter(Mode::Waiting(back));
                        }
                        reload().await;
                    }
                    say(kept.map(|_| match root.trim().is_empty() {
                        true => "No address is kept for that network now.".to_string(),
                        false => format!("Kept: that network is at {}.", root.trim()),
                    }));
                }
                _ => {
                    if typed(&mut root, &key) {
                        with(|ui| ui.mode = Mode::Provider { chain, root, back });
                    }
                }
            },
            Mode::Holdings(selected) => match code {
                "Esc" | "q" => enter(Mode::Menu),
                "r" => reload().await,
                "m" => more(List::Wrapped).await,
                "b" => {
                    // A wrapped token goes only home: the form says where.
                    if let Some(wrapped) = with(|ui| ui.holdings.wrapped.get(selected).cloned()) {
                        let Mode::Send { mut fields, .. } = new_form() else {
                            return Ok(());
                        };
                        fields[TOKEN] = wrapped.token.to_string();
                        // (Where its home network is, if this device has sent there: the receiver's name goes before the @.)
                        let tokens = entered();
                        let home = plugin()
                            .used_providers()
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .find(|used| used.chain == wrapped.home_chain);
                        fields[TO] = home
                            .map(|used| format!("@{}", used.provider))
                            .unwrap_or_default();
                        // (Where this screen was left while that was
                        // asked, no form opens over the one they chose.)
                        if entered() == tokens {
                            say(Ok(String::new()));
                            enter(Mode::Send {
                                fields,
                                focus: AMOUNT,
                                seen: None,
                            });
                        }
                    }
                }
                _ => {
                    let (rows, gone) = with(|ui| (ui.holdings.wrapped.len(), ui.gone));
                    if let Some(row) = moved(code, selected, rows, gone) {
                        with(|ui| ui.mode = Mode::Holdings(row));
                    } else if let Some(screen) = screen_of(code) {
                        say(Ok(String::new()));
                        enter(screen);
                    }
                }
            },
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

impl EventsHandler for View {
    async fn transfers_changed(&self) -> Result<()> {
        reload().await;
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
            api::events::api_dispatch(&View, &m.method, &m.body).await
        }
    },
}
