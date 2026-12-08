//! The bridge on a terminal: `bridge`'s `/cli.view.wasm`, the same module
//! under clpsi and under the web terminal.
//!
//! The screens of `../MOCK.md`: what was RECEIVED AND IS NOT YET IN YOUR
//! BALANCE, with the transfers you were given below it (the first screen,
//! and the one the view opens on when something arrived); SEND to another
//! chain; what is ON ITS WAY; and the WRAPPED tokens here with what is
//! LOCKED here for other chains.
//!
//! A page does not carry a transfer: of one from another chain it shows
//! the chain and the number the person entered and whether it was
//! received here, and Enter on it shows the relay app's own sentence, with
//! the carrier program's command.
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

/// What comes before a command in the relay app's sentence.
const COMMAND_FOLLOWS: &str = "The carrier program can: ";

/// How many transfers one screen asks for.
pub const PAGE: u32 = 20;

/// The fields of the send form, in order.
const TOKEN: usize = 0;
const AMOUNT: usize = 1;
const CHAIN: usize = 2;
const ACCOUNT: usize = 3;
const DAYS: usize = 4;
const LABELS: [&str; 5] = ["Token", "Amount", "To chain", "To account", "Proof kept for (days)"];

#[derive(Clone, Default, PartialEq)]
enum Mode {
    /// The four screens, to choose from.
    #[default]
    Menu,
    /// Screen 1: the form, and which field is typed into.
    Send { fields: [String; 5], focus: usize },
    /// Screen 2: which transfer is selected.
    Sent(usize),
    /// The first screen: which row is selected, of what was received and
    /// is not yet in the balance, and then of the transfers given.
    Waiting(usize),
    /// The same screen, typing a link: the sending chain and the number.
    Link { fields: [String; 2], focus: usize },
    /// Screen 4: which wrapped token is selected.
    Holdings(usize),
}

#[derive(Default)]
struct Ui {
    screen: Option<Screen>,
    mode: Mode,
    signed_in: bool,
    loaded: bool,
    sent: Vec<api::Progress>,
    waiting: Vec<api::Waiting>,
    /// A transfer opened by its link with nobody signed in: shown, not kept.
    shown: Option<api::Waiting>,
    deposits: Vec<api::Deposit>,
    /// Delivered here for the account, and waiting to be received.
    delivered: Vec<api::Delivered>,
    /// Why the delivered transfers cannot be listed, where they cannot.
    not_listed: String,
    /// What the bridge holds for the account.
    held: Vec<api::HeldTransfer>,
    holdings: api::Holdings,
    message: String,
    failed: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
    static READ: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    // (A transaction waits for the user: no limit of the view's.)
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

const MENU_HINT: &str = "w received and waiting   s send   o on its way   h wrapped and locked   Esc leave";
const SEND_HINT: &str = "Tab the next field   Enter send   Esc back";
const SENT_HINT: &str = "↑↓ a transfer   r read again   Esc back";
const WAITING_HINT: &str = "↑↓ a row   Enter take into balance, receive, or try again   l open a link   f forget   r read again   Esc back";
const LINK_HINT: &str = "type the sending chain's id and the transfer's number   Tab the next field   Enter open   Esc cancel";
const HOLDINGS_HINT: &str = "↑↓ a wrapped token   b send it back   r read again   Esc back";

fn hint_of(mode: &Mode) -> &'static str {
    match mode {
        Mode::Menu => MENU_HINT,
        Mode::Send { .. } => SEND_HINT,
        Mode::Sent(_) => SENT_HINT,
        Mode::Waiting(_) => WAITING_HINT,
        Mode::Link { .. } => LINK_HINT,
        Mode::Holdings(_) => HOLDINGS_HINT,
    }
}

fn enter(mode: Mode) {
    term::client().hint(hint_of(&mode).to_string());
    with(|ui| ui.mode = mode);
}

fn new_form() -> Mode {
    let mut fields: [String; 5] = Default::default();
    fields[DAYS] = api::DEFAULT_DAYS.to_string();
    Mode::Send { fields, focus: TOKEN }
}

/// A chain's id, short enough for a row.
fn short(chain: &str) -> String {
    match chain.get(..8) {
        Some(first) if chain.len() > 8 => format!("{first}…"),
        _ => chain.to_string(),
    }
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

/// What this chain can say of a transfer from another chain.
fn waiting_state(row: &api::Waiting) -> String {
    match row.state.as_str() {
        state::RECEIVED => "Received.".to_string(),
        state::NOT_RECEIVED => "Not received here yet.".to_string(),
        _ => format!("Not known: {}", row.problem),
    }
}

/// The transfers of the screen: those the user was given, and one opened by its link.
fn waiting_rows(ui: &Ui) -> Vec<&api::Waiting> {
    ui.waiting.iter().chain(ui.shown.iter()).collect()
}

/// How many rows of the first screen come before the transfers given:
/// what is in the deposit, what was delivered, what is held.
fn before_links(ui: &Ui) -> usize {
    ui.deposits.len() + ui.delivered.len() + ui.held.len()
}

/// What pressing Enter on a delivered transfer will come to, where it is
/// not simply received.
fn delivered_note(row: &api::Delivered) -> String {
    match row.would.as_str() {
        api::would::APPLIED => "Enter receive".to_string(),
        api::would::HELD => format!("Enter receive (it will be held: {})", row.why),
        api::would::DROPPED => format!("Enter receive (it will be dropped: {})", row.why),
        api::would::SENT_BACK => "Enter receive (it will be sent back)".to_string(),
        _ => "not received until this chain's producers endorse a channel for that chain".to_string(),
    }
}

fn redraw() {
    with(|ui| {
        let Some(mut screen) = ui.screen.take() else { return };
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
            match &ui.mode {
                Mode::Menu => {
                    lines.push(Line::styled("Bridge", head));
                    lines.push(Line::styled("  A token is locked on the chain it comes from, and the receiver gets it wrapped on the other.", dim));
                    lines.push(Line::from(""));
                    let count = |n: usize, one: &str, many: &str| match (ui.loaded, n) {
                        (false, _) | (_, 0) => String::new(),
                        (_, 1) => format!("   1 {one}"),
                        (_, n) => format!("   {n} {many}"),
                    };
                    hits.push((lines.len(), "w".to_string()));
                    let given = match (ui.loaded, ui.waiting.len()) {
                        (false, _) | (_, 0) => String::new(),
                        (_, n) => format!("   {n} you were given"),
                    };
                    let here = match (ui.loaded, ui.delivered.len(), ui.held.len()) {
                        (false, _, _) | (_, 0, 0) => String::new(),
                        (_, d, 0) => format!("   {d} delivered"),
                        (_, 0, h) => format!("   {h} held"),
                        (_, d, h) => format!("   {d} delivered   {h} held"),
                    };
                    lines.push(Line::styled(format!("  w   Received, not yet in your balance{}{here}{given}", count(ui.deposits.len(), "to take into your balance", "to take into your balance")), bold));
                    hits.push((lines.len(), "s".to_string()));
                    lines.push(Line::styled("  s   Send to another chain", bold));
                    hits.push((lines.len(), "o".to_string()));
                    lines.push(Line::styled(format!("  o   On its way{}", count(ui.sent.len(), "transfer you sent", "transfers you sent")), bold));
                    hits.push((lines.len(), "h".to_string()));
                    lines.push(Line::styled(format!("  h   Wrapped tokens here, and what is locked here{}", count(ui.holdings.wrapped.len(), "wrapped token", "wrapped tokens")), bold));
                    if ui.loaded && !ui.signed_in {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Sign in to send, and to receive what waits for you.", dim));
                    }
                }
                Mode::Send { fields, focus } => {
                    lines.push(Line::styled("Send to another chain", head));
                    lines.push(Line::from(""));
                    let first = lines.len();
                    for (i, label) in LABELS.iter().enumerate() {
                        lines.push(Line::from(format!("  {label:<24}{}", fields[i])));
                    }
                    cursor = Some((26 + fields[*focus].chars().count() as u16, (first + *focus) as u16));
                    lines.push(Line::from(""));
                    lines.push(Line::styled("  Token: its number or its symbol. To chain: that chain's id (64 hex digits).", dim));
                    lines.push(Line::styled("  The amount is locked here. The receiver gets the same amount wrapped on the other chain,", dim));
                    lines.push(Line::styled("  which can be sent back at any time. A wrapped token is sent only to its home chain.", dim));
                    lines.push(Line::styled("  Check the account on the other chain: this chain cannot see whether it exists there.", dim));
                    lines.push(Line::styled("  Enter sends: one transaction.", dim));
                }
                Mode::Sent(selected) => {
                    lines.push(Line::styled("On its way", head));
                    if ui.sent.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  Nothing you sent from this device is on its way." } else { "  …" }, dim));
                    }
                    for (i, row) in ui.sent.iter().enumerate() {
                        hits.push((lines.len(), format!("row:{i}")));
                        lines.push(Line::styled(
                            format!("{} {} {} to {} on chain {}   number {}", mark(i == *selected), row.amount, row.token_name, row.receiver, short(&row.to_chain), row.seq),
                            row_style(i == *selected),
                        ));
                    }
                    if let Some(row) = ui.sent.get(*selected) {
                        let chain = short(&row.to_chain);
                        lines.push(Line::from(""));
                        lines.push(Line::styled(format!("{} {} to {} on chain {chain}", row.amount, row.token_name, row.receiver), head));
                        let first = if row.locked { "Locked here" } else { "Wrapped token on its way home from here" };
                        lines.push(Line::from(format!("  (1) {first:<44}{:>20}", if row.state == state::SENT { "done" } else { "not known" })));
                        lines.push(Line::from(format!("  (2) {:<44}{:>20}", format!("Received on chain {chain}"), "not known here")));
                        match row.state.as_str() {
                            state::SENT => lines.push(Line::from("  Sent. It arrives when somebody carries it.")),
                            state::NOT_SENT => lines.push(Line::styled("  The relay app does not know this transfer yet.", dim)),
                            _ => lines.push(Line::styled(format!("  Whether it was sent is asked of the relay app, which could not say: {}", row.problem), Style::new().fg(Color::Yellow))),
                        }
                        lines.push(Line::from(""));
                        lines.push(Line::styled("  Anyone can carry it to that chain, at any time. What that chain's bridge is opened with:", dim));
                        lines.push(Line::from(format!("  {}", row.link)));
                    }
                }
                Mode::Waiting(_) | Mode::Link { .. } => {
                    let selected = match &ui.mode {
                        Mode::Waiting(selected) => Some(*selected),
                        _ => None,
                    };
                    // FIRST what arrived: it is here, and one press takes it.
                    lines.push(Line::styled("Received, not yet in your balance", head));
                    if ui.deposits.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  Nothing." } else { "  …" }, dim));
                    }
                    for (i, deposit) in ui.deposits.iter().enumerate() {
                        hits.push((lines.len(), format!("row:{i}")));
                        lines.push(Line::styled(format!("{} {} {}   Enter take into balance", mark(selected == Some(i)), deposit.amount, deposit.token_name), row_style(selected == Some(i))));
                    }
                    lines.push(Line::from(""));
                    // Then what was delivered here and waits for the
                    // bridge to receive it: it is on this chain, so its
                    // amount and token are known.
                    lines.push(Line::styled("Waiting for you: delivered", head));
                    if !ui.not_listed.is_empty() {
                        for line in wrapped(&ui.not_listed, (area.width as usize).saturating_sub(4)) {
                            lines.push(Line::styled(format!("  {line}"), dim));
                        }
                    } else if ui.delivered.is_empty() {
                        lines.push(Line::styled("  Nothing.", dim));
                    }
                    for (i, row) in ui.delivered.iter().enumerate() {
                        let at = ui.deposits.len() + i;
                        hits.push((lines.len(), format!("row:{at}")));
                        lines.push(Line::styled(
                            format!("{} {} {} from chain {}   number {}   {}", mark(selected == Some(at)), row.amount, row.token_name, short(&row.from_chain), row.seq, delivered_note(row)),
                            row_style(selected == Some(at)),
                        ));
                    }
                    // What the bridge took and holds, with why.
                    if !ui.held.is_empty() {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("Held", head));
                    }
                    for (i, row) in ui.held.iter().enumerate() {
                        let at = ui.deposits.len() + ui.delivered.len() + i;
                        hits.push((lines.len(), format!("row:{at}")));
                        lines.push(Line::styled(
                            format!("{} {} {} from chain {}   number {}   {}   Enter try again", mark(selected == Some(at)), row.amount, row.token_name, short(&row.from_chain), row.seq, row.why),
                            row_style(selected == Some(at)),
                        ));
                    }
                    lines.push(Line::from(""));
                    // Then the transfers the person was given and that
                    // are not here: the chain and the number they entered.
                    lines.push(Line::styled("Waiting for you: not delivered here yet", head));
                    let rows = waiting_rows(ui);
                    if rows.is_empty() {
                        lines.push(Line::styled("  No transfer you were given is waiting. l opens one by its link.", dim));
                    }
                    for (i, row) in rows.iter().enumerate() {
                        let at = before_links(ui) + i;
                        hits.push((lines.len(), format!("row:{at}")));
                        lines.push(Line::styled(
                            format!("{} from chain {}   number {}   {}", mark(selected == Some(at)), short(&row.from_chain), row.seq, waiting_state(row)),
                            row_style(selected == Some(at)),
                        ));
                    }
                    lines.push(Line::styled("  A page does not carry a transfer yet: its proof is on the other chain, which a page cannot ask.", dim));
                    lines.push(Line::styled("  The carrier program carries it; what it delivered shows above. Enter on a transfer says how.", dim));
                    if let Mode::Link { fields, focus } = &ui.mode {
                        lines.push(Line::from(""));
                        lines.push(Line::styled("Open a transfer by its link", head));
                        let first = lines.len();
                        lines.push(Line::from(format!("  From chain   {}", fields[0])));
                        lines.push(Line::from(format!("  Number       {}", fields[1])));
                        cursor = Some((15 + fields[*focus].chars().count() as u16, (first + *focus) as u16));
                    }
                }
                Mode::Holdings(selected) => {
                    lines.push(Line::styled("Wrapped tokens here", head));
                    if ui.holdings.wrapped.is_empty() {
                        lines.push(Line::styled(if ui.loaded { "  None: no token of another chain has arrived here." } else { "  …" }, dim));
                    }
                    for (i, wrapped) in ui.holdings.wrapped.iter().enumerate() {
                        hits.push((lines.len(), format!("row:{i}")));
                        lines.push(Line::styled(
                            format!("{} {:<20} home: chain {}, token {}   b send back", mark(i == *selected), wrapped.token_name, short(&wrapped.home_chain), wrapped.home_token),
                            row_style(i == *selected),
                        ));
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::styled("Locked here for other chains", head));
                    if ui.holdings.locked.is_empty() {
                        lines.push(Line::styled("  Nothing you sent from this device is locked here.", dim));
                    }
                    for locked in &ui.holdings.locked {
                        lines.push(Line::from(format!("  {:<20} chain {}   {}", locked.token_name, short(&locked.chain), locked.amount)));
                    }
                }
            }
            lines.push(Line::from(""));
            let colour = if ui.failed { Color::LightRed } else { Color::Green };
            // A COMMAND TO COPY (the relay app's sentence ends with the
            // carrier program's): the sentence wrapped as any, then the
            // command by itself, from the first column, with nothing of
            // the view's in it: no indent, no break between words. A
            // frame is as wide as the screen and no wider, so a command
            // longer than that continues on the next row at the exact
            // column where the row ended.
            let (words, command) = match ui.message.split_once(COMMAND_FOLLOWS) {
                Some((words, command)) => (format!("{words}{}", COMMAND_FOLLOWS.trim_end()), Some(command.trim().to_string())),
                None => (ui.message.clone(), None),
            };
            for line in wrapped(&words, (area.width as usize).saturating_sub(4)) {
                lines.push(Line::styled(format!("  {line}"), Style::new().fg(colour)));
            }
            if let Some(command) = command {
                lines.push(Line::from(""));
                let letters: Vec<char> = command.chars().collect();
                for row in letters.chunks((area.width as usize).max(1)) {
                    lines.push(Line::from(row.iter().collect::<String>()));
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
}

fn say(result: Result<String>) {
    with(|ui| match result {
        Ok(text) => {
            ui.message = text;
            ui.failed = false;
        }
        Err(error) => {
            ui.message = match error.kind() {
                kind::NOT_SIGNED_IN => "Sign in to send, and to receive what waits for you.".to_string(),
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
            // What is here for anybody; then the signed-in account's own.
            let holdings = plugin().holdings().await?;
            let own = async {
                let sent = plugin().sent(Page::first(PAGE)).await?;
                let waiting = plugin().waiting(Page::first(PAGE)).await?;
                let deposits = plugin().deposits().await?;
                // What was delivered is the relay app's to list: where
                // its page cannot, the plugin's sentence is shown.
                let delivered = plugin().delivered().await.map_err(|error| error.text().to_string());
                let held = plugin().held().await?;
                Ok::<_, pcp::Error>((sent, waiting, deposits, delivered, held))
            };
            let own = match own.await {
                Ok(own) => Some(own),
                Err(error) if error.kind() == kind::NOT_SIGNED_IN => None,
                Err(error) => return Err(error),
            };
            with(|ui| {
                ui.loaded = true;
                ui.holdings = holdings;
                ui.signed_in = own.is_some();
                let (sent, waiting, deposits, delivered, held) = own.map(|(s, w, d, v, h)| (s.edges, w.edges, d, v, h)).unwrap_or((Vec::new(), Vec::new(), Vec::new(), Ok(Vec::new()), Vec::new()));
                (ui.delivered, ui.not_listed) = match delivered {
                    Ok(rows) => (rows, String::new()),
                    Err(why) => (Vec::new(), why),
                };
                ui.held = held;
                ui.sent = sent.into_iter().map(|e| e.node).collect();
                ui.waiting = waiting.into_iter().map(|e| e.node).collect();
                ui.deposits = deposits;
                if ui.signed_in {
                    ui.shown = None;
                }
                let rows = ui.waiting.len() + ui.shown.iter().count() + before_links(ui);
                match &mut ui.mode {
                    Mode::Sent(selected) => *selected = (*selected).min(ui.sent.len().saturating_sub(1)),
                    Mode::Waiting(selected) => *selected = (*selected).min(rows.saturating_sub(1)),
                    Mode::Holdings(selected) => *selected = (*selected).min(ui.holdings.wrapped.len().saturating_sub(1)),
                    _ => {}
                }
            });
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

/// A row chosen with the keys or by a click.
fn moved(code: &str, selected: usize, rows: usize) -> Option<usize> {
    let last = rows.saturating_sub(1);
    match code {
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
            term::client().hint(MENU_HINT.to_string());
            reload().await;
            // What arrived for the signed-in account is what they came for.
            if with(|ui| ui.signed_in && before_links(ui) > 0) {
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
            Mode::Send { mut fields, mut focus } => match code {
                "Esc" => enter(Mode::Menu),
                "Tab" | "Down" => {
                    focus = (focus + 1) % fields.len();
                    with(|ui| ui.mode = Mode::Send { fields, focus });
                }
                "BackTab" | "Up" => {
                    focus = (focus + fields.len() - 1) % fields.len();
                    with(|ui| ui.mode = Mode::Send { fields, focus });
                }
                "Enter" => {
                    let days = fields[DAYS].trim();
                    let Ok(days) = (if days.is_empty() { Ok(api::DEFAULT_DAYS) } else { days.parse::<u16>() }) else {
                        say(Err(pcp::Error::new("a proof is kept 1 to 30 days")));
                        return Ok(());
                    };
                    say(Ok("Sending: one transaction…".to_string()));
                    let sent = plugin().send(fields[TOKEN].clone(), fields[AMOUNT].clone(), fields[CHAIN].clone(), fields[ACCOUNT].clone(), days).await;
                    match sent {
                        Ok(receipt) => {
                            // It is on its way: shown there, selected.
                            reload().await;
                            let chain = fields[CHAIN].trim().to_lowercase();
                            let at = with(|ui| ui.sent.iter().position(|row| Some(row.seq) == receipt.seq && row.to_chain == chain).unwrap_or(0));
                            enter(Mode::Sent(at));
                            say(Ok(receipt.text));
                        }
                        Err(error) => say(Err(error)),
                    }
                }
                _ => {
                    if typed(&mut fields[focus], &key) {
                        with(|ui| ui.mode = Mode::Send { fields, focus });
                    }
                }
            },
            Mode::Sent(selected) => match code {
                "Esc" | "q" => enter(Mode::Menu),
                "r" => reload().await,
                _ => {
                    if let Some(row) = moved(code, selected, with(|ui| ui.sent.len())) {
                        with(|ui| ui.mode = Mode::Sent(row));
                    } else if let Some(screen) = screen_of(code) {
                        enter(screen);
                    }
                }
            },
            Mode::Waiting(selected) => {
                let (transfers, deposits, delivered, held) = with(|ui| (waiting_rows(ui).into_iter().cloned().collect::<Vec<_>>(), ui.deposits.clone(), ui.delivered.clone(), ui.held.clone()));
                let first_link = deposits.len() + delivered.len() + held.len();
                match code {
                    "Esc" | "q" => enter(Mode::Menu),
                    "r" => reload().await,
                    "l" => enter(Mode::Link { fields: Default::default(), focus: 0 }),
                    "f" => {
                        if let Some(row) = selected.checked_sub(first_link).and_then(|at| transfers.get(at)) {
                            if with(|ui| ui.shown.take().is_some_and(|shown| shown.seq == row.seq && shown.from_chain == row.from_chain)) {
                                say(Ok(String::new()));
                            } else {
                                let result = plugin().forget_link(row.from_chain.clone(), row.seq).await;
                                say(result.map(|_| format!("Transfer number {} from chain {} is no longer shown here. It can still be received by its link.", row.seq, short(&row.from_chain))));
                                reload().await;
                            }
                        }
                    }
                    "Enter" => {
                        if let Some(deposit) = deposits.get(selected) {
                            say(Ok("Taking it into your balance…".to_string()));
                            let taken = plugin().take(deposit.token).await;
                            reload().await;
                            say(taken.map(|receipt| receipt.text));
                        } else if let Some(row) = delivered.get(selected - deposits.len()) {
                            // ONE press: the plugin sends what it takes.
                            say(Ok("Receiving…".to_string()));
                            let received = plugin().receive(row.from_chain.clone(), row.seq).await;
                            reload().await;
                            say(received.map(|received| received.text));
                        } else if let Some(row) = held.get(selected - deposits.len() - delivered.len()) {
                            say(Ok("Trying again…".to_string()));
                            let again = plugin().try_again(row.from_chain.clone(), row.seq).await;
                            reload().await;
                            say(again.map(|again| again.text));
                        } else if let Some(row) = transfers.get(selected - first_link) {
                            // The relay app's answer, as it gives it: that
                            // it is here, or how it is carried.
                            let received = plugin().receive(row.from_chain.clone(), row.seq).await;
                            reload().await;
                            say(received.map(|received| received.text));
                        }
                    }
                    _ => {
                        if let Some(row) = moved(code, selected, transfers.len() + first_link) {
                            with(|ui| ui.mode = Mode::Waiting(row));
                        } else if let Some(screen) = screen_of(code) {
                            enter(screen);
                        }
                    }
                }
            }
            Mode::Link { mut fields, mut focus } => match code {
                "Esc" => enter(Mode::Waiting(0)),
                "Tab" | "Down" | "BackTab" | "Up" => {
                    focus = 1 - focus;
                    with(|ui| ui.mode = Mode::Link { fields, focus });
                }
                "Enter" => {
                    let Ok(seq) = fields[1].trim().parse::<u64>() else {
                        say(Err(pcp::Error::new("a transfer's number is digits")));
                        return Ok(());
                    };
                    let chain = fields[0].trim().to_string();
                    // Kept for the signed-in account; shown to anybody.
                    let opened = match plugin().add_link(chain.clone(), seq).await {
                        Err(error) if error.kind() == kind::NOT_SIGNED_IN => plugin().transfer(chain, seq).await.map(|shown| (shown, false)),
                        other => other.map(|kept| (kept, true)),
                    };
                    match opened {
                        Ok((transfer, kept)) => {
                            enter(Mode::Waiting(0));
                            if kept {
                                reload().await;
                                let at = with(|ui| ui.waiting.iter().position(|row| row.seq == transfer.seq && row.from_chain == transfer.from_chain).unwrap_or(0));
                                with(|ui| ui.mode = Mode::Waiting(before_links(ui) + at));
                                say(Ok(String::new()));
                            } else {
                                with(|ui| ui.shown = Some(transfer));
                                say(Ok("Sign in to keep it in this list.".to_string()));
                            }
                        }
                        Err(error) => say(Err(error)),
                    }
                }
                _ => {
                    if typed(&mut fields[focus], &key) {
                        with(|ui| ui.mode = Mode::Link { fields, focus });
                    }
                }
            },
            Mode::Holdings(selected) => match code {
                "Esc" | "q" => enter(Mode::Menu),
                "r" => reload().await,
                "b" => {
                    // A wrapped token goes only home: the form says where.
                    if let Some(wrapped) = with(|ui| ui.holdings.wrapped.get(selected).cloned()) {
                        let Mode::Send { mut fields, .. } = new_form() else { return Ok(()) };
                        fields[TOKEN] = wrapped.token.to_string();
                        fields[CHAIN] = wrapped.home_chain;
                        say(Ok(String::new()));
                        enter(Mode::Send { fields, focus: AMOUNT });
                    }
                }
                _ => {
                    if let Some(row) = moved(code, selected, with(|ui| ui.holdings.wrapped.len())) {
                        with(|ui| ui.mode = Mode::Holdings(row));
                    } else if let Some(screen) = screen_of(code) {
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
