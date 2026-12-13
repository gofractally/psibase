//! The exchange on a terminal: `exchange`'s `/cli/cli.wasm`.
//!
//! Five screens: the markets; one market's book with its last executions;
//! its bars as a chart of characters; what is the user's own (orders,
//! stops, loans, lending, liquidity), each row with what can be done to
//! it; and the user's trading balances with the market's vaults. It draws
//! what its app's plugin answers and holds no arithmetic and no wording of
//! its own for anything the web page shows too: every amount, price,
//! status, row action, ticket layout, receipt and line of news is the
//! plugin's text, so that both views say the same of the same state. It reads when a screen opens, when
//! the plugin says what it holds changed, and when the user asks (`r`);
//! nothing polls.
//!
//! Everything the exchange does can be asked for here: a TICKET (an
//! order, a margin loan, lending, liquidity, a new market, a deposit, a
//! withdrawal) is filled in as text, shows the plugin's estimate before
//! it is sent, and says "applied in block N" when the chain applied it.
//! What then changed arrives by the plugin's events; nothing is shown as
//! done from a reply.
//!
//! Every key has a region to point at: the tabs, a market's row, a
//! level's row (it opens a limit ticket at that price), the chart's
//! controls, a position's row and its actions, a ticket's fields, sides,
//! parts and buttons.

pub mod chart;
mod ticket;

use exchange_client_api::{self as api, events::ApiHandler as EventsHandler};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Markets,
    Book,
    Chart,
    Mine,
    Funds,
}

const TABS: [(Tab, &str, &str); 5] = [
    (Tab::Markets, "1", "Markets"),
    (Tab::Book, "2", "Book"),
    (Tab::Chart, "3", "Chart"),
    (Tab::Mine, "4", "Mine"),
    (Tab::Funds, "5", "Funds"),
];
/// What is the user's own, as the fourth screen lists it.
/// A page of the history screen.
const HISTORY_ROWS: u32 = 50;
const KINDS: [&str; 5] = ["Orders", "Stops", "Loans", "Lending", "Liquidity"];
/// How many bars the chart shows at each zoom.
const ZOOMS: [usize; 4] = [30, 60, 120, 200];

/// The label of what a ticket would spend from (the page's words too).
pub(crate) const AVAILABLE: &str = "Available in your trading balance";

/// One of the user's own rows: its cells, and what the plugin says of it
/// (its words, and what can be done to it).
#[derive(Clone, Default)]
struct OwnRow {
    cells: Vec<String>,
    shown: api::Shown,
}

/// The key that asks for a row's action: by what the action is.
fn action_key(kind: &str) -> &'static str {
    match kind {
        "cancel" | "cancel_stop" => "c",
        "settle" | "claim_stop" | "claim" => "s",
        "repay" => "p",
        _ => "u",
    }
}

#[derive(Default)]
struct Desk {
    /// Whether the exchange reads the user's balances on this device,
    /// and the line that asks where it does not: the plugin's.
    access: api::Access,
    screen: Option<Screen>,
    tab: Tab,
    user: String,
    markets: Vec<api::Market>,
    more_markets: bool,
    markets_end: String,
    selected: usize,
    /// The market that is open.
    market: Option<api::Market>,
    bids: Vec<api::Level>,
    asks: Vec<api::Level>,
    more_bids: bool,
    more_asks: bool,
    trades: Vec<api::Trade>,
    interval: usize,
    zoom: usize,
    bars: Vec<api::Candle>,
    /// The cursor of the oldest bar shown, where older ones exist.
    older: Option<String>,
    /// Bars before this cursor are shown; none: the latest.
    before: Option<String>,
    kind: usize,
    mine: Vec<OwnRow>,
    more_mine: bool,
    /// The row of `mine` an action is about.
    chosen: usize,
    /// The trading balances in the open market's two tokens.
    funds: Vec<api::Funds>,
    /// The ticket that is open, in place of the screen.
    ticket: Option<ticket::Ticket>,
    /// A command is on its way: no other is sent meanwhile.
    busy: bool,
    /// A market's number being typed.
    typing: Option<String>,
    message: String,
    failed: bool,
    /// The user's history at the exchange, while it is on the screen
    /// (Funds, `h`): its rows, the newest first, and the cursor of older ones.
    history: Option<History>,
    /// What the plugin last said of the news of the chain.
    news: Option<api::Liveness>,
}

#[derive(Default)]
struct History {
    rows: Vec<api::HistoryRow>,
    older: Option<String>,
    /// The first row on the screen.
    top: usize,
}

/// How many history rows a screen of this height shows (a row is two
/// lines; the tabs, the headings, the keys, the message and the news line
/// keep theirs).
fn history_page(height: usize) -> usize {
    (height.saturating_sub(12) / 2).max(1)
}

/// THE ONE PLACE an account's name is drawn in this view: `@name`, whole,
/// in the colour kept for names. The `@` is the mark that does not depend
/// on colour. Never applied to text somebody else wrote.
pub(crate) fn account(name: &str) -> Span<'static> {
    Span::styled(
        format!("@{name}"),
        Style::new()
            .fg(Color::LightMagenta)
            .add_modifier(Modifier::BOLD),
    )
}

/// The footer's line: whether news of the chain is arriving. "Heard" is
/// when this device was told of a block, not the block's own time. A view
/// is drawn when something happens, so it says WHEN, and does not count.
fn news(d: &Desk, out: &mut Drawing) {
    let Some(l) = &d.news else {
        out.line(Line::styled("  ○ no block heard of yet", dim()));
        return;
    };
    // The words are the plugin's; the mark and the colour are this view's.
    let (mark, style) = match l.state.as_str() {
        "stalled" => ("✖", Style::new().fg(RED).add_modifier(Modifier::BOLD)),
        "behind" => (
            "▲",
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ),
        "fresh" => ("●", dim()),
        _ => ("○", dim()),
    };
    let text = &l.text;
    out.line(Line::styled(format!("  {mark} {text}"), style));
}

fn history(d: &Desk, view: &History, height: usize, out: &mut Drawing) {
    let per = history_page(height);
    out.line(Line::from(vec![
        Span::styled("  Your exchange history: what ", head()),
        account(&d.user),
        Span::styled(" did at ", head()),
        account(&host::service()),
        Span::styled(", newest first", head()),
    ]));
    out.line(Line::styled("  Trades as a taker and as a maker, orders, stops, lending, loans, liquidity. Deposits and withdrawals are in your wallet's history.", dim()));
    out.line(Line::styled(
        format!(
            "  {:<20} {:<10} {:<30} {:>14} {:>9}",
            "Time (UTC)", "Market", "What", "Price", "Block"
        ),
        dim(),
    ));
    if view.rows.is_empty() {
        out.line(Line::styled(
            "  Nothing yet: your trades, orders and the rest appear here as you make them.",
            dim(),
        ));
    }
    for row in view.rows.iter().skip(view.top).take(per) {
        let what = if row.role.is_empty() {
            row.title.clone()
        } else {
            format!("{} ({})", row.title, row.role)
        };
        out.line(Line::from(format!(
            "  {:<20} {:<10} {:<30} {:>14} {:>9}",
            row.when,
            row.pair,
            what,
            if row.price.is_empty() {
                "—"
            } else {
                row.price.as_str()
            },
            if row.block == 0 {
                "—".to_string()
            } else {
                row.block.to_string()
            }
        )));
        // What moved, under it.
        let moved = match (row.paid.is_empty(), row.received.is_empty()) {
            (false, false) => format!("paid {} · received {}", row.paid, row.received),
            (false, true) => format!("paid {}", row.paid),
            (true, false) => format!("received {}", row.received),
            (true, true) => String::new(),
        };
        let under = [moved, row.note.clone()]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        if !under.is_empty() {
            out.line(Line::styled(format!("  {:<20} {under}", ""), dim()));
        }
    }
    out.line(Line::from(""));
    let mut keys = Vec::new();
    if view.top + per < view.rows.len() || view.older.is_some() {
        keys.push(("o", "Older"));
    }
    if view.top > 0 {
        keys.push(("u", "Newer"));
    }
    keys.push(("h", "Back to funds"));
    actions(&keys, out);
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::new(Desk { zoom: 1, interval: 2, ..Desk::default() });
    static BOOK: Watcher = Watcher::new();
    static BARS: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Desk) -> R) -> R {
    DESK.with(|d| f(&mut d.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn hint(tab: Tab) -> &'static str {
    match tab {
        Tab::Markets => "↑↓ a market   Enter open   / by number   n new market   m more   r read again   Esc leave",
        Tab::Book => "b buy   s sell   x margin   a level: limit there   m more depth   r read again   Esc markets",
        Tab::Chart => "[ ] bar length   - + zoom   < older   > latest   b buy   s sell   r read again   Esc markets",
        Tab::Mine => "← → what   ↑↓ a row   its actions below   e collect everything   m more   Esc markets",
        Tab::Funds => "d deposit   w withdraw   h your history   l lend   a add liquidity   x margin   e collect everything   Esc markets",
    }
}

fn interval_name(seconds: u32) -> &'static str {
    match seconds {
        5 => "5s",
        15 => "15s",
        60 => "1m",
        3600 => "1h",
        _ => "1d",
    }
}

pub(crate) const GREEN: Color = Color::Green;
pub(crate) const RED: Color = Color::LightRed;

pub(crate) fn head() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

pub(crate) fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// What is drawn: lines, and the regions that stand for keys (line,
/// column, width, key).
#[derive(Default)]
pub(crate) struct Drawing {
    lines: Vec<Line<'static>>,
    hits: Vec<(usize, u16, u16, String)>,
}

impl Drawing {
    pub(crate) fn line(&mut self, line: Line<'static>) {
        self.lines.push(line);
    }
    /// A whole line that stands for a key.
    pub(crate) fn row(&mut self, line: Line<'static>, key: impl Into<String>) {
        self.hits.push((self.lines.len(), 0, u16::MAX, key.into()));
        self.lines.push(line);
    }
    /// A line of pieces, each with the key it stands for (empty: none).
    pub(crate) fn pieces(&mut self, pieces: Vec<(String, Style, &str)>) {
        let mut x = 0u16;
        let mut spans = Vec::new();
        for (text, style, key) in pieces {
            let width = text.chars().count() as u16;
            if !key.is_empty() {
                self.hits
                    .push((self.lines.len(), x, width, key.to_string()));
            }
            x += width;
            spans.push(Span::styled(text, style));
        }
        self.lines.push(Line::from(spans));
    }
}

fn tabs(d: &Desk, out: &mut Drawing) {
    let mut pieces = Vec::new();
    for (tab, key, name) in TABS {
        let style = if d.tab == tab {
            Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::new()
        };
        // (While a ticket is open a digit is a figure, not a screen.)
        pieces.push((
            format!(" {key} {name} "),
            style,
            if d.ticket.is_some() { "" } else { key },
        ));
        pieces.push((" ".to_string(), Style::new(), ""));
    }
    if let Some(market) = &d.market {
        pieces.push((
            format!("  {}  #{}  {}", market.pair, market.id, market.price),
            head(),
            "",
        ));
        pieces.push((format!("   as of block {}", market.block), dim(), ""));
    }
    out.pieces(pieces);
    out.line(Line::from(""));
}

fn markets(d: &Desk, out: &mut Drawing) {
    out.line(Line::styled(
        format!(
            "  {:<6} {:<16} {:>16} {:>20} {:>20}  {}",
            "#", "Market", "Price", "Base liquidity", "Quote liquidity", "Mode"
        ),
        head(),
    ));
    if d.markets.is_empty() {
        out.line(Line::styled("  No market yet.", dim()));
    }
    for (i, market) in d.markets.iter().enumerate() {
        let mark = if i == d.selected { "▸" } else { " " };
        let style = if i == d.selected {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        out.row(
            Line::styled(
                format!(
                    "{mark} {:<6} {:<16} {:>16} {:>20} {:>20}  {}{}",
                    market.id,
                    market.pair,
                    market.price,
                    market.base_liquidity,
                    market.quote_liquidity,
                    market.mode,
                    // (The plugin's, worked out on this device: the user's
                    // markets lead the list.)
                    if market.mark.is_empty() {
                        String::new()
                    } else {
                        format!("  · {}", market.mark)
                    }
                ),
                style,
            ),
            format!("row:{i}"),
        );
    }
    if d.more_markets {
        out.row(Line::styled("  and more (m)", dim()), "m");
    }
    // The one line that asks to read the user's balances, where the
    // plugin says it is to be asked: never in the way.
    if !d.access.text.is_empty() {
        out.line(Line::from(""));
        out.pieces(vec![
            (format!("  {}  ", d.access.text), dim(), ""),
            (
                format!(" g  {} ", d.access.button),
                Style::new().add_modifier(Modifier::REVERSED),
                "g",
            ),
        ]);
    }
    if let Some(typed) = &d.typing {
        out.line(Line::from(""));
        out.line(Line::from(format!("  Open market number: {typed}_")));
    }
    out.line(Line::from(""));
    out.pieces(vec![
        ("  ".to_string(), Style::new(), ""),
        (
            " n New market ".to_string(),
            Style::new().add_modifier(Modifier::REVERSED),
            "n",
        ),
    ]);
}

fn book(d: &Desk, height: usize, out: &mut Drawing) {
    let Some(market) = &d.market else {
        out.line(Line::styled("  Open a market first (1).", dim()));
        return;
    };
    out.line(Line::from(vec![
        Span::raw(format!(
            "  Relay reserves {}   {}   {}   ",
            market.base_reserve_text, market.quote_reserve_text, market.rules_text
        )),
        Span::styled(
            market.mode.clone(),
            if market.funding_paused {
                Style::new().fg(RED)
            } else {
                dim()
            },
        ),
    ]));
    // What each token's issuer has a say over, and where its terms are:
    // stated for whoever trades here.
    for token in [&market.base, &market.quote] {
        if !token.say.is_empty() {
            out.line(Line::styled(
                format!("  {}. Terms: {}", token.say, token.terms_url),
                dim(),
            ));
        }
    }
    out.line(Line::from(""));
    // The book on the left, the last executions on the right, line by line.
    let side = (height.saturating_sub(9) / 2).clamp(3, 20);
    let mut left: Vec<(Line<'static>, String)> = Vec::new();
    left.push((
        Line::styled(
            format!(
                "  {:>14} {:>16} {:>16}",
                format!("Price {}", market.quote.symbol),
                format!("Amount {}", market.base.symbol),
                format!("Total {}", market.quote.symbol)
            ),
            head(),
        ),
        String::new(),
    ));
    let asks: Vec<&api::Level> = d.asks.iter().take(side).collect();
    for _ in asks.len()..side {
        left.push((Line::from(""), String::new()));
    }
    for level in asks.iter().rev() {
        left.push((
            Line::styled(
                format!(
                    "  {:>14} {:>16} {:>16}",
                    level.price, level.size_text, level.total_quote_text
                ),
                Style::new().fg(RED),
            ),
            format!("level:0:{}", level.price_ticks),
        ));
    }
    left.push((
        Line::styled(
            format!("  {:>14}   spread {}", market.price, market.spread_text),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        String::new(),
    ));
    for level in d.bids.iter().take(side) {
        left.push((
            Line::styled(
                format!(
                    "  {:>14} {:>16} {:>16}",
                    level.price, level.size_text, level.total_quote_text
                ),
                Style::new().fg(GREEN),
            ),
            format!("level:1:{}", level.price_ticks),
        ));
    }
    let mut right: Vec<Line<'static>> = vec![Line::styled(
        format!("{:>14} {:>14}  {}", "Price", "Size", "Time (UTC)"),
        head(),
    )];
    if d.trades.is_empty() {
        right.push(Line::styled("  No executions the node still keeps.", dim()));
    }
    for trade in d.trades.iter().take(left.len().saturating_sub(1)) {
        let mark = if trade.kind == "trade" {
            String::new()
        } else {
            format!("  {}", trade.kind)
        };
        right.push(Line::styled(
            format!(
                "{:>14} {:>14}  {}{mark}",
                trade.price, trade.size, trade.time
            ),
            Style::new().fg(if trade.sell { RED } else { GREEN }),
        ));
    }
    for (i, (line, key)) in left.into_iter().enumerate() {
        let width: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
        let mut spans = line.spans;
        spans.push(Span::raw(" ".repeat(54usize.saturating_sub(width))));
        if let Some(other) = right.get(i) {
            spans.extend(
                other
                    .spans
                    .iter()
                    .cloned()
                    .map(|s| Span::styled(s.content, other.style.patch(s.style))),
            );
        }
        if !key.is_empty() {
            out.hits.push((out.lines.len(), 0, 52, key));
        }
        out.line(Line::from(spans));
    }
    if d.more_asks || d.more_bids {
        out.row(Line::styled("  more depth (m)", dim()), "m");
    }
    out.line(Line::from(""));
    actions(&[("b", "Buy"), ("s", "Sell"), ("x", "Margin loan")], out);
}

/// A line of things that can be asked for, each a key and a region.
fn actions(what: &[(&str, &str)], out: &mut Drawing) {
    let mut pieces = vec![("  ".to_string(), Style::new(), "")];
    for (key, name) in what {
        pieces.push((
            format!(" {key} {name} "),
            Style::new().add_modifier(Modifier::REVERSED),
            *key,
        ));
        pieces.push(("  ".to_string(), Style::new(), ""));
    }
    out.pieces(pieces);
}

fn bars(d: &Desk, width: usize, height: usize, out: &mut Drawing) {
    let Some(market) = &d.market else {
        out.line(Line::styled("  Open a market first (1).", dim()));
        return;
    };
    let on = Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED);
    let mut controls: Vec<(String, Style, &str)> = vec![("  ".to_string(), Style::new(), "")];
    const KEYS: [&str; 5] = ["bar:0", "bar:1", "bar:2", "bar:3", "bar:4"];
    for (i, seconds) in api::INTERVALS.iter().enumerate() {
        controls.push((
            format!(" {} ", interval_name(*seconds)),
            if i == d.interval { on } else { Style::new() },
            KEYS[i],
        ));
    }
    controls.push(("    ".to_string(), Style::new(), ""));
    controls.push((" - ".to_string(), Style::new(), "-"));
    controls.push((format!(" {} bars ", ZOOMS[d.zoom]), dim(), ""));
    controls.push((" + ".to_string(), Style::new(), "+"));
    controls.push(("    ".to_string(), Style::new(), ""));
    if d.older.is_some() {
        controls.push((" < older ".to_string(), Style::new(), "<"));
    }
    if d.before.is_some() {
        controls.push((" > latest ".to_string(), Style::new(), ">"));
    }
    out.pieces(controls);
    if d.bars.is_empty() {
        out.line(Line::from(""));
        out.line(Line::styled(
            "  No bars: no trades in what the node still keeps, at this bar length.",
            dim(),
        ));
        return;
    }
    const AXIS: usize = 14;
    let cols = width.saturating_sub(AXIS + 1).min(ZOOMS[d.zoom]).max(1);
    let rows = height.saturating_sub(8).clamp(4, 40);
    let drawn = chart::chart(&d.bars, market.price_precision, cols, rows);
    let range = drawn.high - drawn.low;
    for (r, row) in drawn.cells.iter().enumerate() {
        // The price of a row's middle, on the first, the middle and the last row.
        let label = if r == 0 || r == rows / 2 || r + 1 == rows {
            chart::axis(drawn.high - (r as f64 + 0.5) * range / rows as f64, range)
        } else {
            String::new()
        };
        let mut spans = vec![Span::styled(
            format!("{label:>width$} ", width = AXIS),
            dim(),
        )];
        for cell in row {
            let style = match cell {
                chart::Cell::Wick { up } | chart::Cell::Body { up, .. } => {
                    Style::new().fg(if *up { GREEN } else { RED })
                }
                _ => dim(),
            };
            spans.push(Span::styled(cell.glyph().to_string(), style));
        }
        out.line(Line::from(spans));
    }
    let volume: String = drawn
        .volume
        .iter()
        .map(|v| chart::volume_glyph(*v))
        .collect();
    out.line(Line::from(vec![
        Span::styled(
            format!(
                "{:>width$} ",
                format!("vol {}", market.base.symbol),
                width = AXIS
            ),
            dim(),
        ),
        Span::styled(volume, dim()),
    ]));
    // The first and the last bar's time, under their columns.
    let shown = &d.bars[d.bars.len() - drawn.shown..];
    let (first, last) = (&shown[0], &shown[shown.len() - 1]);
    let space =
        cols.saturating_sub(drawn.first + first.label.chars().count() + last.label.chars().count());
    out.line(Line::styled(
        format!(
            "{:>width$} {}{}{}{}",
            "",
            " ".repeat(drawn.first),
            first.label,
            " ".repeat(space),
            if shown.len() > 1 {
                last.label.as_str()
            } else {
                ""
            },
            width = AXIS
        ),
        dim(),
    ));
    out.line(Line::from(format!(
        "  {}  last {}  close {} {}   volume {} {}   {} trades{}",
        interval_name(api::INTERVALS[d.interval]),
        last.label,
        last.close_text,
        market.quote.symbol,
        last.volume_text,
        market.base.symbol,
        last.trades,
        if last.complete {
            ""
        } else {
            "   (this bar is still open)"
        }
    )));
}

fn mine(d: &Desk, width: usize, out: &mut Drawing) {
    const KEYS: [&str; 5] = ["kind:0", "kind:1", "kind:2", "kind:3", "kind:4"];
    let mut pieces: Vec<(String, Style, &str)> = vec![("  ".to_string(), Style::new(), "")];
    for (i, name) in KINDS.iter().enumerate() {
        let style = if i == d.kind {
            Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else {
            Style::new()
        };
        pieces.push((format!(" {name} "), style, KEYS[i]));
        pieces.push((" ".to_string(), Style::new(), ""));
    }
    out.pieces(pieces);
    out.line(Line::from(""));
    if d.user.is_empty() {
        out.line(Line::styled("  Sign in to see what is yours.", dim()));
        return;
    }
    let titles: &[&str] = match d.kind {
        0 => &["Market", "Order", "Price", "Remaining", "Earned", "Status"],
        1 => &[
            "Market", "Order", "Trigger", "Armed", "Bought", "Returned", "Status",
        ],
        2 => &[
            "Market",
            "Position",
            "Liquidated at",
            "Owed",
            "Pledged",
            "Surplus",
            "Status",
        ],
        _ => &["Market", "Position", "Worth"],
    };
    // As many columns as the kind has, in the width there is.
    let column = (width.saturating_sub(2) / titles.len())
        .saturating_sub(1)
        .clamp(8, 20);
    let cells = |row: &[String]| {
        row.iter()
            .map(|cell| format!("{cell:<column$}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    out.line(Line::styled(
        format!(
            "  {}",
            cells(&titles.iter().map(|t| t.to_string()).collect::<Vec<_>>())
        ),
        head(),
    ));
    if d.mine.is_empty() {
        out.line(Line::styled("  None.", dim()));
    }
    for (i, row) in d.mine.iter().enumerate() {
        let chosen = i == d.chosen;
        out.row(
            Line::styled(
                format!("{} {}", if chosen { "▸" } else { " " }, cells(&row.cells)),
                if chosen {
                    Style::new().add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                },
            ),
            format!("own:{i}"),
        );
    }
    if d.more_mine {
        out.row(Line::styled("  and more (m)", dim()), "m");
    }
    out.line(Line::from(""));
    // The row that is chosen, in the plugin's words, and what can be done
    // to it (the plugin's too: its label, by the key of what it is).
    let chosen = d.mine.get(d.chosen);
    if let Some(row) = chosen {
        let said = [
            &row.shown.what,
            &row.shown.detail,
            &row.shown.amount,
            &row.shown.status,
        ]
        .into_iter()
        .filter(|t| !t.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ");
        out.line(Line::styled(format!("  {said}"), dim()));
        out.line(Line::from(""));
    }
    let mut what: Vec<(&str, &str)> = chosen.map_or(Vec::new(), |row| {
        row.shown
            .actions
            .iter()
            .map(|a| (action_key(&a.draft.kind), a.label.as_str()))
            .collect()
    });
    what.push(("e", "Collect everything"));
    actions(&what, out);
}

fn funds(d: &Desk, out: &mut Drawing) {
    if d.user.is_empty() {
        out.line(Line::styled(
            "  Sign in to see what the exchange holds for you.",
            dim(),
        ));
        return;
    }
    out.line(Line::from(vec![
        Span::styled("  Your trading balances: what ", head()),
        account(&host::service()),
        Span::styled(" holds for ", head()),
        account(&d.user),
    ]));
    out.line(Line::styled("  What the exchange pays (fills, proceeds, repaid collateral) lands here, not in your wallet: withdraw to move it.", dim()));
    if d.market.is_none() {
        out.line(Line::styled("  Open a market (1) to see its two tokens; a deposit or a withdrawal takes any token's number.", dim()));
    }
    for held in &d.funds {
        out.line(Line::from(format!(
            "  {:<10} {:<34} as of block {}",
            held.token.symbol, held.held_text, held.block
        )));
    }
    out.line(Line::from(""));
    actions(
        &[
            ("d", "Deposit"),
            ("w", "Withdraw"),
            ("e", "Collect everything"),
            ("h", "Your history"),
        ],
        out,
    );
    let Some(market) = &d.market else { return };
    out.line(Line::from(""));
    out.line(Line::styled(
        format!("  {}   {}", market.pair, market.mode),
        head(),
    ));
    out.line(Line::from(format!(
        "  Lending vaults' cash   {}   {}",
        market.vault_base_text, market.vault_quote_text
    )));
    out.line(Line::from(format!(
        "  Relay reserves         {}   {}",
        market.base_reserve_text, market.quote_reserve_text
    )));
    if !market.maturity_text.is_empty() {
        out.line(Line::from(format!(
            "  Lending term ends      {} (UTC)",
            market.maturity_text
        )));
    }
    out.line(Line::from(""));
    actions(
        &[("l", "Lend"), ("a", "Add liquidity"), ("x", "Margin loan")],
        out,
    );
    actions(
        &[
            ("L", "Process liquidations"),
            ("P", "Process stop orders"),
            ("R", "Renew lending term"),
        ],
        out,
    );
}

fn redraw() {
    with(|d| {
        let Some(mut screen) = d.screen.take() else {
            return;
        };
        let (cols, rows) = screen.size();
        let mut out = Drawing::default();
        tabs(d, &mut out);
        match (&d.ticket, d.tab) {
            (Some(ticket), _) => ticket.draw(&mut out),
            (None, Tab::Markets) => markets(d, &mut out),
            (None, Tab::Book) => book(d, rows as usize, &mut out),
            (None, Tab::Chart) => bars(d, cols as usize, rows as usize, &mut out),
            (None, Tab::Mine) => mine(d, cols as usize, &mut out),
            (None, Tab::Funds) => match &d.history {
                Some(view) => history(d, view, rows as usize, &mut out),
                None => funds(d, &mut out),
            },
        }
        out.line(Line::from(""));
        out.line(Line::styled(
            format!("  {}", d.message),
            Style::new().fg(if d.failed { RED } else { GREEN }),
        ));
        news(d, &mut out);
        screen.draw(|frame| {
            let area = frame.area();
            for (line, x, width, key) in out.hits.drain(..) {
                if (line as u16) < area.height && x < area.width {
                    term::hit(
                        Rect::new(
                            area.x + x,
                            area.y + line as u16,
                            width.min(area.width - x),
                            1,
                        ),
                        key,
                    );
                }
            }
            frame.render_widget(Paragraph::new(std::mem::take(&mut out.lines)), area);
        });
        d.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|d| match result {
        Ok(text) => {
            d.message = text;
            d.failed = false;
        }
        Err(error) => {
            // The wallet has to ask the person first (a deposit, a
            // withdrawal, reading balances): said plainly; the request's
            // id is the wallet's business and is not shown.
            d.message = if error.kind() == pcp::kind::NEEDS_USER {
                APPROVE_FIRST.to_string()
            } else {
                error.text().to_string()
            };
            d.failed = true;
        }
    });
    redraw();
}

/// Said when the wallet has to ask the person before something is sent.
pub const APPROVE_FIRST: &str = "Approve it in your wallet, then send it here again.";

/// Whether the exchange reads the user's balances, and the line that asks.
async fn read_access() {
    if let Ok(access) = plugin().access().await {
        with(|d| d.access = access);
        redraw();
    }
}

/// The user pressed the button: asked in the wallet's own view.
async fn grant() {
    match plugin().grant().await {
        Ok(access) => with(|d| d.access = access),
        Err(error) => say(Err(error)),
    }
    redraw();
}

async fn load_markets(more: bool) -> Result<()> {
    let page = match with(|d| (more && d.more_markets).then(|| d.markets_end.clone())) {
        Some(end) => Page::after(50, end),
        None => Page::first(50),
    };
    let appended = page.after.is_some();
    let found = plugin().markets(page).await?;
    with(|d| {
        if !appended {
            d.markets.clear();
        }
        d.more_markets = found.page_info.has_next_page;
        d.markets_end = found.page_info.end_cursor.clone();
        d.markets.extend(found.edges.into_iter().map(|e| e.node));
        d.selected = d.selected.min(d.markets.len().saturating_sub(1));
    });
    Ok(())
}

/// The open market's book and last executions, as the plugin holds them.
async fn load_book(rows: u32) -> Result<()> {
    let watcher = BOOK.with(Watcher::clone);
    watcher
        .run(|| async move {
            let Some(id) = with(|d| d.market.as_ref().map(|m| m.id)) else {
                return Ok(());
            };
            let market = plugin().market(id).await?;
            let bids = plugin().book(id, true, Page::first(rows)).await?;
            let asks = plugin().book(id, false, Page::first(rows)).await?;
            with(|d| {
                if d.market.as_ref().map(|m| m.id) != Some(id) {
                    return;
                }
                d.market = Some(market);
                d.more_bids = bids.page_info.has_next_page;
                d.more_asks = asks.page_info.has_next_page;
                d.bids = bids.edges.into_iter().map(|e| e.node).collect();
                d.asks = asks.edges.into_iter().map(|e| e.node).collect();
            });
            Ok(())
        })
        .await
}

async fn load_trades() -> Result<()> {
    let Some(id) = with(|d| d.market.as_ref().map(|m| m.id)) else {
        return Ok(());
    };
    let found = plugin().trades(id, Page::first(40)).await?;
    with(|d| {
        if d.market.as_ref().map(|m| m.id) == Some(id) {
            d.trades = found.edges.into_iter().map(|e| e.node).collect();
        }
    });
    Ok(())
}

async fn load_bars() -> Result<()> {
    let watcher = BARS.with(Watcher::clone);
    watcher
        .run(|| async move {
            let Some((id, interval, count, before)) = with(|d| {
                d.market.as_ref().map(|m| {
                    (
                        m.id,
                        api::INTERVALS[d.interval],
                        ZOOMS[d.zoom],
                        d.before.clone(),
                    )
                })
            }) else {
                return Ok(());
            };
            let page = match before.clone() {
                Some(cursor) => Page::before(count.min(100) as u32, cursor),
                None => Page::last(count.min(100) as u32),
            };
            let found = plugin().candles(id, interval, page).await?;
            with(|d| {
                if d.market.as_ref().map(|m| m.id) != Some(id)
                    || api::INTERVALS[d.interval] != interval
                    || d.before != before
                {
                    return;
                }
                d.older = found
                    .page_info
                    .has_previous_page
                    .then(|| found.page_info.start_cursor.clone());
                d.bars = found.edges.into_iter().map(|e| e.node).collect();
            });
            Ok(())
        })
        .await
}

async fn load_mine(more: bool) -> Result<()> {
    if with(|d| d.user.is_empty()) {
        return Ok(());
    }
    let (kind, market) = with(|d| (d.kind, d.market.as_ref().map_or(0, |m| m.id)));
    let size = with(|d| if more { d.mine.len() as u32 + 20 } else { 20 }).min(100);
    let page = Page::first(size);
    let cell = |text: &String| text.clone();
    let (rows, more_there): (Vec<OwnRow>, bool) = match kind {
        0 => {
            let found = plugin().orders(market, page).await?;
            (
                found
                    .nodes()
                    .map(|o| OwnRow {
                        cells: vec![
                            cell(&o.pair),
                            cell(&o.shown.what),
                            cell(&o.price),
                            cell(&o.remaining),
                            cell(&o.proceeds),
                            cell(&o.shown.status),
                        ],
                        shown: o.shown.clone(),
                    })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
        1 => {
            let found = plugin().stops(page).await?;
            (
                found
                    .nodes()
                    .map(|s| OwnRow {
                        cells: vec![
                            cell(&s.pair),
                            cell(&s.shown.what),
                            cell(&s.trigger),
                            cell(&s.remaining),
                            cell(&s.received),
                            cell(&s.returned),
                            cell(&s.shown.status),
                        ],
                        shown: s.shown.clone(),
                    })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
        2 => {
            let found = plugin().loans(market, page).await?;
            (
                found
                    .nodes()
                    .map(|l| OwnRow {
                        cells: vec![
                            cell(&l.pair),
                            cell(&l.shown.what),
                            cell(&l.price),
                            cell(&l.owed),
                            cell(&l.collateral),
                            cell(&l.surplus),
                            cell(&l.shown.status),
                        ],
                        shown: l.shown.clone(),
                    })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
        3 => {
            let found = plugin().lending(market, page).await?;
            (
                found
                    .nodes()
                    .map(|s| OwnRow {
                        cells: vec![cell(&s.pair), cell(&s.shown.what), cell(&s.worth)],
                        shown: s.shown.clone(),
                    })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
        _ => {
            let found = plugin().liquidity(market, page).await?;
            (
                found
                    .nodes()
                    .map(|s| OwnRow {
                        cells: vec![cell(&s.pair), cell(&s.shown.what), cell(&s.worth)],
                        shown: s.shown.clone(),
                    })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
    };
    with(|d| {
        if d.kind == kind {
            d.mine = rows;
            d.more_mine = more_there;
            d.chosen = d.chosen.min(d.mine.len().saturating_sub(1));
        }
    });
    Ok(())
}

/// The user's trading balances in the open market's two tokens, as the
/// plugin holds them (it keeps them current by what the exchange moves).
async fn load_funds() -> Result<()> {
    let Some(tokens) = with(|d| {
        (!d.user.is_empty()).then(|| {
            d.market
                .as_ref()
                .map_or(Vec::new(), |m| vec![m.base.id, m.quote.id])
        })
    }) else {
        return Ok(());
    };
    let found = plugin().funds(tokens).await?;
    with(|d| d.funds = found);
    Ok(())
}

/// The user's history: its newest rows, or the ones older than those shown.
async fn load_history(older: bool) -> Result<()> {
    if with(|d| d.user.is_empty()) {
        return Err(pcp::Error::new("Sign in to see your history."));
    }
    let after = with(|d| {
        if older {
            d.history.as_ref().and_then(|h| h.older.clone())
        } else {
            None
        }
    });
    let page = match after {
        Some(cursor) => Page::after(HISTORY_ROWS, cursor),
        None => Page::first(HISTORY_ROWS),
    };
    let found = plugin().history(0, page).await?;
    with(|d| {
        let view = d.history.get_or_insert_with(History::default);
        if !older {
            view.rows.clear();
            view.top = 0;
        }
        view.older = found
            .page_info
            .has_next_page
            .then(|| found.page_info.end_cursor.clone());
        view.rows.extend(found.edges.into_iter().map(|e| e.node));
    });
    Ok(())
}

/// The estimate of the ticket that is open, asked of the plugin (again).
async fn estimate() {
    let Some((draft, asked)) = with(|d| {
        // (A ticket that cannot be filled in has nothing to estimate.)
        d.ticket
            .as_mut()
            .filter(|t| t.form.problem.is_empty())
            .map(|t| {
                t.asked += 1;
                (t.draft(), t.asked)
            })
    }) else {
        return;
    };
    let answer = plugin().estimate(draft).await;
    with(|d| {
        if let Some(ticket) = d.ticket.as_mut().filter(|t| t.asked == asked) {
            ticket.estimate = Some(match answer {
                Ok(estimate) => estimate,
                Err(error) => api::Estimate {
                    problem: error.text().to_string(),
                    ..api::Estimate::default()
                },
            });
        }
    });
    redraw();
}

/// Opens the ticket the plugin lays out for `draft` (its kind, market,
/// side, and the row's price or what is owned), in place of the screen.
async fn open_ticket(draft: api::Draft) {
    let form = match plugin().form(draft).await {
        Ok(form) => form,
        Err(error) => return say(Err(error)),
    };
    let ticket = ticket::Ticket::new(form);
    term::client().hint(ticket.hint());
    with(|d| {
        d.message = String::new();
        d.failed = false;
        d.ticket = Some(ticket);
    });
    redraw();
    estimate().await;
}

fn draft(kind: &str, market: u64, side: bool) -> api::Draft {
    api::Draft {
        kind: kind.to_string(),
        market,
        side,
        ..api::Draft::default()
    }
}

/// The ticket was laid out again (its side or its kind changed).
async fn lay_out(asked: api::Draft) {
    match plugin().form(asked).await {
        Ok(form) => {
            if let Some(hint) = with(|d| {
                d.ticket.as_mut().map(|t| {
                    t.lay_out(form);
                    t.hint()
                })
            }) {
                term::client().hint(hint);
            }
            redraw();
            estimate().await;
        }
        Err(error) => say(Err(error)),
    }
}

/// A part of what is available: the plugin resolves it and says the
/// amount, which is written in the field.
async fn part(percent: u32) {
    let Some(mut asked) = with(|d| d.ticket.as_ref().map(|t| t.draft())) else {
        return;
    };
    asked.amount = format!("{percent}%");
    match plugin().estimate(asked).await {
        Ok(estimate) if estimate.problem.is_empty() && !estimate.amount.is_empty() => {
            with(|d| {
                if let Some(ticket) = d.ticket.as_mut() {
                    ticket.set("amount", &estimate.amount);
                }
            });
            redraw();
            self::estimate().await;
        }
        Ok(estimate) => say(Err(pcp::Error::new(estimate.problem))),
        Err(error) => say(Err(error)),
    }
}

/// One ticket with nothing to fill in, sent: its receipt in the plugin's
/// words ("… applied in block N"), or the service's own words for why
/// not. Nothing shown changes from the reply.
async fn command(draft: api::Draft) {
    if with(|d| std::mem::replace(&mut d.busy, true)) {
        return;
    }
    say(Ok("Sending…".to_string()));
    let result = plugin().place(draft).await;
    with(|d| d.busy = false);
    say(result.map(|receipt| receipt.text));
}

/// Sends the ticket that is open. It stays open where it was refused.
async fn send_ticket() {
    let Some(draft) = with(|d| {
        if d.busy {
            return None;
        }
        let ticket = d.ticket.as_mut()?;
        ticket.sending = true;
        d.busy = true;
        Some(ticket.draft())
    }) else {
        return;
    };
    redraw();
    let result = plugin().place(draft).await;
    let tab = with(|d| {
        d.busy = false;
        match (&result, d.ticket.as_mut()) {
            (Ok(_), _) => d.ticket = None,
            (Err(_), Some(ticket)) => ticket.sending = false,
            _ => {}
        }
        d.tab
    });
    if result.is_ok() {
        term::client().hint(hint(tab).to_string());
    }
    say(result.map(|receipt| receipt.text));
}

/// Everything the user's orders, liquidated loans and triggered stops
/// would pay, claimed: bounded stretches, one transaction each, until the
/// list was read to its end. What was done is said in the plugin's words.
async fn collect() {
    if with(|d| std::mem::replace(&mut d.busy, true)) {
        return;
    }
    say(Ok("Collecting…".to_string()));
    let (mut cursor, mut said) = (String::new(), String::new());
    let mut result = Ok(());
    for _ in 0..25 {
        match plugin().settle_all(cursor.clone()).await {
            Ok(done) => {
                said = done.text;
                cursor = done.next;
                if cursor.is_empty() {
                    break;
                }
            }
            Err(error) => {
                result = Err(error);
                break;
            }
        }
    }
    with(|d| d.busy = false);
    say(result.map(|()| said));
}

/// A ticket about the open market, or words for why there is none.
async fn market_ticket(kind: &str, side: bool) {
    match with(|d| d.market.as_ref().map(|m| m.id)) {
        Some(market) => open_ticket(draft(kind, market, side)).await,
        None => say(Err(pcp::Error::new("Open a market first (1)."))),
    }
}

/// What a key asks of the row of `mine` that is chosen: the action of
/// the plugin's that the key stands for, sent, or its ticket opened.
async fn row_action(code: &str) {
    let Some(action) = with(|d| {
        d.mine.get(d.chosen).and_then(|row| {
            row.shown
                .actions
                .iter()
                .find(|a| action_key(&a.draft.kind) == code)
                .cloned()
        })
    }) else {
        return;
    };
    if action.form {
        open_ticket(action.draft).await
    } else {
        command(action.draft).await
    }
}

fn book_rows() -> u32 {
    with(|d| {
        d.screen
            .as_ref()
            .map_or(10, |s| (s.size().1 as u32).saturating_sub(9) / 2)
    })
    .clamp(3, 20)
}

/// What the screen in front shows, read (again).
async fn load(tab: Tab) {
    let result = match tab {
        Tab::Markets => load_markets(false).await,
        Tab::Book => match load_book(book_rows()).await {
            Ok(()) => load_trades().await,
            Err(error) => Err(error),
        },
        Tab::Chart => load_bars().await,
        Tab::Mine => load_mine(false).await,
        Tab::Funds => load_funds().await,
    };
    if let Err(error) = result {
        say(Err(error));
    }
    redraw();
}

async fn show(tab: Tab) {
    with(|d| {
        d.tab = tab;
        d.typing = None;
        d.history = None;
    });
    term::client().hint(hint(tab).to_string());
    redraw();
    load(tab).await;
}

/// A market the plugin opened becomes the one on the screen.
async fn open(opened: Result<api::Market>) {
    match opened {
        Ok(market) => {
            with(|d| {
                d.message = String::new();
                d.failed = false;
                d.market = Some(market);
                d.bids.clear();
                d.asks.clear();
                d.trades.clear();
                d.bars.clear();
                d.before = None;
                d.older = None;
                d.funds.clear();
            });
            show(Tab::Book).await;
        }
        Err(error) => say(Err(error)),
    }
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|d| match &mut d.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                d.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(hint(Tab::Markets).to_string());
            match plugin().summary().await {
                Ok(summary) => with(|d| d.user = summary.user),
                Err(error) => say(Err(error)),
            }
            load(Tab::Markets).await;
            // (Last: nothing waits on it.)
            read_access().await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        // A ticket that offers to let the exchange read the user's
        // balances: asked in the wallet, then laid out again.
        if code == "grant" {
            if let Some(asked) = with(|d| {
                d.ticket
                    .as_ref()
                    .filter(|t| !t.form.ask.is_empty())
                    .map(|t| t.form.draft.clone())
            }) {
                grant().await;
                lay_out(asked).await;
                return Ok(());
            }
        }
        // A ticket takes every key while it is open.
        if let Some(did) = with(|d| d.ticket.as_mut().map(|ticket| ticket.key(code))) {
            match did {
                ticket::Did::Close => {
                    let tab = with(|d| {
                        d.ticket = None;
                        d.tab
                    });
                    term::client().hint(hint(tab).to_string());
                    redraw();
                }
                ticket::Did::Send => send_ticket().await,
                ticket::Did::Changed => {
                    redraw();
                    estimate().await;
                }
                ticket::Did::Layout(asked) => lay_out(asked).await,
                ticket::Did::Part(percent) => part(percent).await,
                ticket::Did::Nothing => redraw(),
            }
            return Ok(());
        }
        // A market's number being typed.
        if let Some(typed) = with(|d| d.typing.clone()) {
            match code {
                "Esc" => with(|d| d.typing = None),
                "Backspace" => with(|d| {
                    if let Some(typed) = &mut d.typing {
                        typed.pop();
                    }
                }),
                "Enter" => {
                    with(|d| d.typing = None);
                    // What was typed is the plugin's to read, or to refuse.
                    match plugin().market_typed(typed).await {
                        Ok(market) => open(plugin().open(market.id).await).await,
                        Err(error) => say(Err(error)),
                    }
                    return Ok(());
                }
                digit
                    if digit.len() == 1
                        && digit.as_bytes()[0].is_ascii_digit()
                        && typed.len() < 19 =>
                {
                    with(|d| {
                        if let Some(typed) = &mut d.typing {
                            typed.push_str(digit);
                        }
                    })
                }
                _ => {}
            }
            redraw();
            return Ok(());
        }
        let tab = with(|d| d.tab);
        match code {
            "Esc" | "q" => {
                if tab == Tab::Markets {
                    term::client().quit();
                } else {
                    show(Tab::Markets).await;
                }
                return Ok(());
            }
            "1" => return Ok(show(Tab::Markets).await),
            "2" => return Ok(show(Tab::Book).await),
            "3" => return Ok(show(Tab::Chart).await),
            "4" => return Ok(show(Tab::Mine).await),
            "5" => return Ok(show(Tab::Funds).await),
            "e" if tab == Tab::Mine || tab == Tab::Funds => return Ok(collect().await),
            "x" if tab != Tab::Markets && tab != Tab::Mine => {
                return Ok(market_ticket("borrow", true).await)
            }
            "b" if tab == Tab::Book || tab == Tab::Chart => {
                return Ok(market_ticket("market", true).await)
            }
            "s" if tab == Tab::Book || tab == Tab::Chart => {
                return Ok(market_ticket("market", false).await)
            }
            "Tab" => {
                let next = TABS
                    [(TABS.iter().position(|(t, _, _)| *t == tab).unwrap_or(0) + 1) % TABS.len()]
                .0;
                return Ok(show(next).await);
            }
            "r" => {
                // The user asks: the node is read again.
                if tab == Tab::Book || tab == Tab::Chart {
                    if with(|d| d.market.is_some()) {
                        if let Err(error) = plugin().refresh().await {
                            say(Err(error));
                            return Ok(());
                        }
                    }
                }
                load(tab).await;
                let block = with(|d| d.market.as_ref().map_or(0, |m| m.block));
                if !with(|d| d.failed) && tab != Tab::Markets && block > 0 {
                    say(Ok(format!("Read at block {block}")));
                }
                return Ok(());
            }
            _ => {}
        }
        match tab {
            Tab::Markets => match code {
                "Up" | "k" => with(|d| d.selected = d.selected.saturating_sub(1)),
                "Down" | "j" => {
                    with(|d| d.selected = (d.selected + 1).min(d.markets.len().saturating_sub(1)))
                }
                "/" => with(|d| d.typing = Some(String::new())),
                "n" => return Ok(open_ticket(draft("create_market", 0, false)).await),
                "g" if with(|d| !d.access.button.is_empty()) => {
                    grant().await;
                    if let Err(error) = load_markets(false).await {
                        say(Err(error));
                    }
                }
                "m" => {
                    if let Err(error) = load_markets(true).await {
                        say(Err(error));
                    }
                }
                "Enter" => {
                    if let Some(id) = with(|d| d.markets.get(d.selected).map(|m| m.id)) {
                        open(plugin().open(id).await).await;
                    }
                }
                row if row.starts_with("row:") => {
                    if let Some(id) = row[4..].parse::<usize>().ok().and_then(|row| {
                        with(|d| {
                            d.selected = row.min(d.markets.len().saturating_sub(1));
                            d.markets.get(row).map(|m| m.id)
                        })
                    }) {
                        open(plugin().open(id).await).await;
                    }
                }
                _ => {}
            },
            Tab::Book => match code {
                "m" => {
                    let rows = with(|d| d.bids.len().max(d.asks.len()) as u32 + 10).min(20);
                    if let Err(error) = load_book(rows).await {
                        say(Err(error));
                    }
                }
                level if level.starts_with("level:") => {
                    // A level pointed at: the ticket the plugin lays out
                    // for it (a limit order at its price).
                    let found = with(|d| {
                        let ticks = level[8..].parse::<u64>().unwrap_or(0);
                        let level = d
                            .bids
                            .iter()
                            .chain(d.asks.iter())
                            .find(|l| l.price_ticks == ticks)
                            .cloned();
                        level.zip(d.market.as_ref().map(|m| m.id))
                    });
                    if let Some((level, market)) = found {
                        return Ok(open_ticket(api::Draft {
                            ticks: level.price_ticks,
                            ..draft("level", market, level.bid)
                        })
                        .await);
                    }
                }
                _ => {}
            },
            Tab::Chart => {
                let changed = with(|d| {
                    let before = (d.interval, d.zoom, d.before.clone());
                    match code {
                        "[" => d.interval = d.interval.saturating_sub(1),
                        "]" => d.interval = (d.interval + 1).min(api::INTERVALS.len() - 1),
                        "-" => d.zoom = d.zoom.saturating_sub(1),
                        "+" | "=" => d.zoom = (d.zoom + 1).min(ZOOMS.len() - 1),
                        "<" | "," => {
                            if let Some(older) = d.older.clone() {
                                d.before = Some(older);
                            }
                        }
                        ">" | "." => d.before = None,
                        bar if bar.starts_with("bar:") => {
                            d.interval = bar[4..]
                                .parse::<usize>()
                                .unwrap_or(d.interval)
                                .min(api::INTERVALS.len() - 1)
                        }
                        _ => {}
                    }
                    if before.0 != d.interval {
                        d.before = None;
                        d.older = None;
                        d.bars.clear();
                    }
                    before != (d.interval, d.zoom, d.before.clone())
                });
                if changed {
                    redraw();
                    if let Err(error) = load_bars().await {
                        say(Err(error));
                    }
                }
            }
            Tab::Mine => {
                let changed = with(|d| {
                    let before = d.kind;
                    match code {
                        "Left" => d.kind = d.kind.saturating_sub(1),
                        "Right" => d.kind = (d.kind + 1).min(KINDS.len() - 1),
                        "Up" => d.chosen = d.chosen.saturating_sub(1),
                        "Down" => d.chosen = (d.chosen + 1).min(d.mine.len().saturating_sub(1)),
                        own if own.starts_with("own:") => {
                            d.chosen = own[4..]
                                .parse::<usize>()
                                .unwrap_or(0)
                                .min(d.mine.len().saturating_sub(1))
                        }
                        kind if kind.starts_with("kind:") => {
                            d.kind = kind[5..]
                                .parse::<usize>()
                                .unwrap_or(d.kind)
                                .min(KINDS.len() - 1)
                        }
                        _ => {}
                    }
                    if before != d.kind {
                        d.mine.clear();
                        d.more_mine = false;
                        d.chosen = 0;
                    }
                    before != d.kind
                });
                if changed || code == "m" {
                    redraw();
                    if let Err(error) = load_mine(code == "m").await {
                        say(Err(error));
                    }
                } else if matches!(code, "c" | "s" | "p" | "u") {
                    return Ok(row_action(code).await);
                }
            }
            Tab::Funds if with(|d| d.history.is_some()) => match code {
                "o" | "u" => {
                    // Older: the next screenful of what is held, then more from the node.
                    let per = with(|d| {
                        history_page(d.screen.as_ref().map_or(30, |s| s.size().1 as usize))
                    });
                    let read = with(|d| {
                        let Some(view) = &mut d.history else {
                            return false;
                        };
                        if code == "u" {
                            view.top = view.top.saturating_sub(per);
                            false
                        } else if view.top + per < view.rows.len() {
                            view.top += per;
                            view.top + per > view.rows.len() && view.older.is_some()
                        } else {
                            view.older.is_some()
                        }
                    });
                    if read {
                        say(load_history(true).await.map(|_| String::new()));
                        return Ok(());
                    }
                }
                "h" | "Backspace" => with(|d| d.history = None),
                _ => {}
            },
            Tab::Funds => match code {
                "h" => {
                    say(load_history(false).await.map(|_| String::new()));
                    return Ok(());
                }
                "d" | "w" => {
                    // Of the open market's quote token, until another number is typed.
                    let market = with(|d| d.market.as_ref().map_or(0, |m| m.id));
                    return Ok(open_ticket(draft(
                        if code == "d" { "deposit" } else { "withdraw" },
                        market,
                        false,
                    ))
                    .await);
                }
                "l" => return Ok(market_ticket("lend", false).await),
                "a" => return Ok(market_ticket("add_liquidity", false).await),
                "L" | "P" | "R" => match with(|d| d.market.as_ref().map(|m| m.id)) {
                    Some(market) => {
                        command(draft(
                            ["liquidate", "process", "renew"]
                                [["L", "P", "R"].iter().position(|k| *k == code).unwrap_or(0)],
                            market,
                            false,
                        ))
                        .await;
                        return Ok(());
                    }
                    None => say(Err(pcp::Error::new("Open a market first (1)."))),
                },
                _ => {}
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
    async fn access_changed(&self) -> Result<()> {
        // What the user lets the exchange read changed: the list is the
        // plugin's to order and mark again.
        read_access().await;
        if with(|d| d.tab == Tab::Markets && d.ticket.is_none()) {
            if let Err(error) = load_markets(false).await {
                say(Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn market_changed(&self, market: u64) -> Result<()> {
        // What the plugin holds of the open market changed: shown from it.
        // A ticket's estimate is of the market as it now is.
        if with(|d| {
            d.ticket
                .as_ref()
                .is_some_and(|t| t.market() == market && !t.sending)
        }) {
            estimate().await;
        }
        if with(|d| d.market.as_ref().map(|m| m.id) == Some(market) && d.tab != Tab::Markets) {
            if let Err(error) = load_book(book_rows()).await {
                say(Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn book_changed(&self, market: u64) -> Result<()> {
        self.market_changed(market).await
    }

    async fn executed(&self, market: u64) -> Result<()> {
        // Something executed in the open market: its executions and its
        // bars are asked for again (the plugin reads them at that block).
        if with(|d| d.market.as_ref().map(|m| m.id) == Some(market) && d.tab != Tab::Markets) {
            let read = async {
                load_trades().await?;
                load_bars().await
            };
            if let Err(error) = read.await {
                say(Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn positions_changed(&self) -> Result<()> {
        if with(|d| d.tab == Tab::Mine) {
            if let Err(error) = load_mine(false).await {
                say(Err(error));
            }
            redraw();
        }
        Ok(())
    }

    async fn history_added(&self, row: api::HistoryRow) -> Result<()> {
        // The new row, whole: on top of what is shown; nothing is read.
        if with(|d| match &mut d.history {
            Some(view) => {
                view.rows.insert(0, row);
                // (Somebody reading older rows keeps their place.)
                if view.top > 0 {
                    view.top += 1;
                }
                true
            }
            None => false,
        }) {
            redraw();
        }
        Ok(())
    }

    async fn head_changed(&self, _head: u32, _stalled: bool) -> Result<()> {
        // News of the chain, or its end: what the plugin heard, drawn in
        // the footer. Asked of the plugin, which asks nobody.
        if let Ok(heard) = plugin().liveness().await {
            with(|d| d.news = Some(heard));
            redraw();
        }
        Ok(())
    }

    async fn funds_changed(&self, _token: u32) -> Result<()> {
        // A trading balance the plugin holds changed: shown from it.
        if with(|d| d.tab == Tab::Funds) {
            if let Err(error) = load_funds().await {
                say(Err(error));
            }
            redraw();
        }
        if with(|d| d.ticket.as_ref().is_some_and(|t| !t.sending)) {
            estimate().await;
        }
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
