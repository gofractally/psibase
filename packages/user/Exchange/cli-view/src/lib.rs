//! The exchange on a terminal: `exchange`'s `/cli.view.wasm`.
//!
//! Five screens: the markets; one market's book with its last executions;
//! its bars as a chart of characters; what is the user's own (orders,
//! stops, loans, lending, liquidity), each row with what can be done to
//! it; and the user's trading balances with the market's vaults. It draws
//! what its app's plugin answers and holds no arithmetic: every amount and
//! price shown is the plugin's text. It reads when a screen opens, when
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

const TABS: [(Tab, &str, &str); 5] =
    [(Tab::Markets, "1", "Markets"), (Tab::Book, "2", "Book"), (Tab::Chart, "3", "Chart"), (Tab::Mine, "4", "Mine"), (Tab::Funds, "5", "Funds")];
/// What is the user's own, as the fourth screen lists it.
/// A page of the history screen.
const HISTORY_ROWS: u32 = 50;
const KINDS: [&str; 5] = ["Orders", "Stops", "Loans", "Lending", "Liquidity"];
/// How many bars the chart shows at each zoom.
const ZOOMS: [usize; 4] = [30, 60, 120, 200];

/// One of the user's own rows: what is shown, and what an action on it
/// names.
#[derive(Clone, Default)]
struct OwnRow {
    cells: Vec<String>,
    market: u64,
    /// Bid, sells base, long, or the base token's vault.
    side: bool,
    ticks: u64,
    generation: u64,
    /// Units of a loan, or shares.
    owned: u64,
    /// Still open (an order), armed (a stop), not liquidated (a loan).
    open: bool,
}

#[derive(Default)]
struct Desk {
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
    Span::styled(format!("@{name}"), Style::new().fg(Color::LightMagenta).add_modifier(Modifier::BOLD))
}

/// The footer's line: whether news of the chain is arriving. "Heard" is
/// when this device was told of a block, not the block's own time. A view
/// is drawn when something happens, so it says WHEN, and does not count.
fn news(d: &Desk, out: &mut Drawing) {
    let Some(l) = &d.news else {
        out.line(Line::styled("  ○ no block heard of yet", dim()));
        return;
    };
    let (mark, text, style) = match l.state.as_str() {
        "stalled" => (
            "✖",
            format!(
                "STALLED: no news for over {} s (last block {} heard {} UTC): {}",
                l.stall_ms / 1000,
                l.head,
                l.heard,
                if l.live { "the chain or this connection stopped" } else { "the stream ended; asking again" }
            ),
            Style::new().fg(RED).add_modifier(Modifier::BOLD),
        ),
        "behind" => ("▲", format!("BEHIND: data at block {}, head {} (heard {} UTC)", l.block, l.head, l.heard), Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
        "fresh" => ("●", format!("head block {} heard {} UTC · data at block {}", l.head, l.heard, l.block), dim()),
        _ => ("○", "not following the chain (no market is open, or nobody is signed in)".to_string(), dim()),
    };
    out.line(Line::styled(format!("  {mark} {text}"), style));
}

fn history(d: &Desk, view: &History, height: usize, out: &mut Drawing) {
    let per = history_page(height);
    out.line(Line::from(vec![Span::styled("  Your exchange history: what ", head()), account(&d.user), Span::styled(" did at ", head()), account(&host::service()), Span::styled(", newest first", head())]));
    out.line(Line::styled("  Trades as a taker and as a maker, orders, stops, lending, loans, liquidity. Deposits and withdrawals are in your wallet's history.", dim()));
    out.line(Line::styled(format!("  {:<20} {:<10} {:<30} {:>14} {:>9}", "Time (UTC)", "Market", "What", "Price", "Block"), dim()));
    if view.rows.is_empty() {
        out.line(Line::styled("  Nothing yet: your trades, orders and the rest appear here as you make them.", dim()));
    }
    for row in view.rows.iter().skip(view.top).take(per) {
        let what = if row.role.is_empty() { row.title.clone() } else { format!("{} ({})", row.title, row.role) };
        out.line(Line::from(format!(
            "  {:<20} {:<10} {:<30} {:>14} {:>9}",
            row.when,
            row.pair,
            what,
            if row.price.is_empty() { "—" } else { row.price.as_str() },
            if row.block == 0 { "—".to_string() } else { row.block.to_string() }
        )));
        // What moved, under it.
        let moved = match (row.paid.is_empty(), row.received.is_empty()) {
            (false, false) => format!("paid {} · received {}", row.paid, row.received),
            (false, true) => format!("paid {}", row.paid),
            (true, false) => format!("received {}", row.received),
            (true, true) => String::new(),
        };
        if !moved.is_empty() {
            out.line(Line::styled(format!("  {:<20} {moved}", ""), dim()));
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
                self.hits.push((self.lines.len(), x, width, key.to_string()));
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
        let style = if d.tab == tab { Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { Style::new() };
        // (While a ticket is open a digit is a figure, not a screen.)
        pieces.push((format!(" {key} {name} "), style, if d.ticket.is_some() { "" } else { key }));
        pieces.push((" ".to_string(), Style::new(), ""));
    }
    if let Some(market) = &d.market {
        pieces.push((format!("  {}  #{}  {}", market.pair, market.id, market.price), head(), ""));
        pieces.push((format!("   as of block {}", market.block), dim(), ""));
    }
    out.pieces(pieces);
    out.line(Line::from(""));
}

fn markets(d: &Desk, out: &mut Drawing) {
    out.line(Line::styled(format!("  {:<6} {:<16} {:>16} {:>20} {:>20}  {}", "#", "Market", "Price", "Base liquidity", "Quote liquidity", "Mode"), head()));
    if d.markets.is_empty() {
        out.line(Line::styled("  No market yet.", dim()));
    }
    for (i, market) in d.markets.iter().enumerate() {
        let mark = if i == d.selected { "▸" } else { " " };
        let style = if i == d.selected { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() };
        out.row(
            Line::styled(
                format!(
                    "{mark} {:<6} {:<16} {:>16} {:>20} {:>20}  {}",
                    market.id, market.pair, market.price, market.base_liquidity, market.quote_liquidity, market.mode
                ),
                style,
            ),
            format!("row:{i}"),
        );
    }
    if d.more_markets {
        out.row(Line::styled("  and more (m)", dim()), "m");
    }
    if let Some(typed) = &d.typing {
        out.line(Line::from(""));
        out.line(Line::from(format!("  Open market number: {typed}_")));
    }
    out.line(Line::from(""));
    out.pieces(vec![("  ".to_string(), Style::new(), ""), (" n New market ".to_string(), Style::new().add_modifier(Modifier::REVERSED), "n")]);
}

fn book(d: &Desk, height: usize, out: &mut Drawing) {
    let Some(market) = &d.market else {
        out.line(Line::styled("  Open a market first (1).", dim()));
        return;
    };
    out.line(Line::from(vec![
        Span::raw(format!("  {} liquidity {}   {} liquidity {}   ", market.base.symbol, market.base_liquidity, market.quote.symbol, market.quote_liquidity)),
        Span::raw(format!("min {} {}   step {} {}   ", market.min_size, market.base.symbol, market.price_step, market.quote.symbol)),
        Span::styled(market.mode.clone(), if market.funding_paused { Style::new().fg(RED) } else { dim() }),
    ]));
    out.line(Line::from(""));
    // The book on the left, the last executions on the right, line by line.
    let side = (height.saturating_sub(9) / 2).clamp(3, 20);
    let mut left: Vec<(Line<'static>, String)> = Vec::new();
    left.push((
        Line::styled(format!("  {:>14} {:>16} {:>16}", format!("Price {}", market.quote.symbol), format!("Size {}", market.base.symbol), format!("Total {}", market.base.symbol)), head()),
        String::new(),
    ));
    let asks: Vec<&api::Level> = d.asks.iter().take(side).collect();
    for _ in asks.len()..side {
        left.push((Line::from(""), String::new()));
    }
    for level in asks.iter().rev() {
        left.push((
            Line::styled(format!("  {:>14} {:>16} {:>16}", level.price, level.size_text, level.total_base_text), Style::new().fg(RED)),
            format!("level:0:{}", level.price_ticks),
        ));
    }
    let spread = if market.spread.is_empty() { "—".to_string() } else { format!("{} ({})", market.spread, market.spread_percent) };
    left.push((Line::styled(format!("  {:>14}   spread {spread}", market.price), Style::new().add_modifier(Modifier::BOLD)), String::new()));
    for level in d.bids.iter().take(side) {
        left.push((
            Line::styled(format!("  {:>14} {:>16} {:>16}", level.price, level.size_text, level.total_base_text), Style::new().fg(GREEN)),
            format!("level:1:{}", level.price_ticks),
        ));
    }
    let mut right: Vec<Line<'static>> = vec![Line::styled(format!("{:>14} {:>14}  {}", "Price", "Size", "Time (UTC)"), head())];
    if d.trades.is_empty() {
        right.push(Line::styled("  No executions the node still keeps.", dim()));
    }
    for trade in d.trades.iter().take(left.len().saturating_sub(1)) {
        let mark = if trade.kind == "trade" { String::new() } else { format!("  {}", trade.kind) };
        right.push(Line::styled(format!("{:>14} {:>14}  {}{mark}", trade.price, trade.size, trade.time), Style::new().fg(if trade.sell { RED } else { GREEN })));
    }
    for (i, (line, key)) in left.into_iter().enumerate() {
        let width: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
        let mut spans = line.spans;
        spans.push(Span::raw(" ".repeat(54usize.saturating_sub(width))));
        if let Some(other) = right.get(i) {
            spans.extend(other.spans.iter().cloned().map(|s| Span::styled(s.content, other.style.patch(s.style))));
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
        pieces.push((format!(" {key} {name} "), Style::new().add_modifier(Modifier::REVERSED), *key));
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
        controls.push((format!(" {} ", interval_name(*seconds)), if i == d.interval { on } else { Style::new() }, KEYS[i]));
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
        out.line(Line::styled("  No bars: no trades in what the node still keeps, at this bar length.", dim()));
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
        let mut spans = vec![Span::styled(format!("{label:>width$} ", width = AXIS), dim())];
        for cell in row {
            let style = match cell {
                chart::Cell::Wick { up } | chart::Cell::Body { up, .. } => Style::new().fg(if *up { GREEN } else { RED }),
                _ => dim(),
            };
            spans.push(Span::styled(cell.glyph().to_string(), style));
        }
        out.line(Line::from(spans));
    }
    let volume: String = drawn.volume.iter().map(|v| chart::volume_glyph(*v)).collect();
    out.line(Line::from(vec![Span::styled(format!("{:>width$} ", format!("vol {}", market.base.symbol), width = AXIS), dim()), Span::styled(volume, dim())]));
    // The first and the last bar's time, under their columns.
    let shown = &d.bars[d.bars.len() - drawn.shown..];
    let (first, last) = (&shown[0], &shown[shown.len() - 1]);
    let space = cols.saturating_sub(drawn.first + first.label.chars().count() + last.label.chars().count());
    out.line(Line::styled(format!("{:>width$} {}{}{}{}", "", " ".repeat(drawn.first), first.label, " ".repeat(space), if shown.len() > 1 { last.label.as_str() } else { "" }, width = AXIS), dim()));
    out.line(Line::from(format!(
        "  {}  last {}  close {} {}   volume {} {}   {} trades{}",
        interval_name(api::INTERVALS[d.interval]),
        last.label,
        last.close_text,
        market.quote.symbol,
        last.volume_text,
        market.base.symbol,
        last.trades,
        if last.complete { "" } else { "   (this bar is still open)" }
    )));
}

fn mine(d: &Desk, width: usize, out: &mut Drawing) {
    const KEYS: [&str; 5] = ["kind:0", "kind:1", "kind:2", "kind:3", "kind:4"];
    let mut pieces: Vec<(String, Style, &str)> = vec![("  ".to_string(), Style::new(), "")];
    for (i, name) in KINDS.iter().enumerate() {
        let style = if i == d.kind { Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED) } else { Style::new() };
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
        0 => &["Market", "Side", "Price", "Remaining", "Earned", "Status"],
        1 => &["Market", "Side", "Trigger", "Armed", "Bought", "Returned", "Status"],
        2 => &["Market", "Side", "Liquidated at", "Owed", "Pledged", "Surplus"],
        _ => &["Market", "Of", "Worth"],
    };
    // As many columns as the kind has, in the width there is.
    let column = (width.saturating_sub(2) / titles.len()).saturating_sub(1).clamp(8, 20);
    let cells = |row: &[String]| row.iter().map(|cell| format!("{cell:<column$}")).collect::<Vec<_>>().join(" ");
    out.line(Line::styled(format!("  {}", cells(&titles.iter().map(|t| t.to_string()).collect::<Vec<_>>())), head()));
    if d.mine.is_empty() {
        out.line(Line::styled("  None.", dim()));
    }
    for (i, row) in d.mine.iter().enumerate() {
        let chosen = i == d.chosen;
        out.row(
            Line::styled(format!("{} {}", if chosen { "▸" } else { " " }, cells(&row.cells)), if chosen { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() }),
            format!("own:{i}"),
        );
    }
    if d.more_mine {
        out.row(Line::styled("  and more (m)", dim()), "m");
    }
    out.line(Line::from(""));
    // What can be done to the row that is chosen, and to everything.
    let mut what: Vec<(&str, &str)> = Vec::new();
    if let Some(row) = d.mine.get(d.chosen) {
        match d.kind {
            0 => what.extend([("c", "Cancel"), ("s", "Settle")]),
            1 if row.open => what.push(("c", "Cancel")),
            1 => what.push(("s", "Claim")),
            2 if row.open => what.push(("p", "Repay")),
            2 => what.push(("s", "Claim surplus")),
            3 => what.push(("u", "Take back")),
            _ => what.push(("u", "Remove")),
        }
    }
    what.push(("e", "Collect everything"));
    actions(&what, out);
}

fn funds(d: &Desk, out: &mut Drawing) {
    if d.user.is_empty() {
        out.line(Line::styled("  Sign in to see what the exchange holds for you.", dim()));
        return;
    }
    out.line(Line::from(vec![Span::styled("  Your trading balances: what ", head()), account(&host::service()), Span::styled(" holds for ", head()), account(&d.user)]));
    out.line(Line::styled("  What the exchange pays (fills, proceeds, repaid collateral) lands here, not in your wallet: withdraw to move it.", dim()));
    if d.market.is_none() {
        out.line(Line::styled("  Open a market (1) to see its two tokens; a deposit or a withdrawal takes any token's number.", dim()));
    }
    for held in &d.funds {
        out.line(Line::from(format!("  {:<10} {:<34} as of block {}", held.token.symbol, if held.held_text.is_empty() { "0".to_string() } else { held.held_text.clone() }, held.block)));
    }
    out.line(Line::from(""));
    actions(&[("d", "Deposit"), ("w", "Withdraw"), ("e", "Collect everything"), ("h", "Your history")], out);
    let Some(market) = &d.market else { return };
    out.line(Line::from(""));
    out.line(Line::styled(format!("  {}   {}", market.pair, market.mode), head()));
    out.line(Line::from(format!("  Lending vaults' cash   {}   {}", market.vault_base_text, market.vault_quote_text)));
    out.line(Line::from(format!("  Relay reserves         {} {}   {} {}", market.base_liquidity, market.base.symbol, market.quote_liquidity, market.quote.symbol)));
    if !market.maturity_text.is_empty() {
        out.line(Line::from(format!("  Lending term ends      {} (UTC)", market.maturity_text)));
    }
    out.line(Line::from(""));
    actions(&[("l", "Lend"), ("a", "Add liquidity"), ("x", "Margin loan")], out);
    actions(&[("L", "Process liquidations"), ("P", "Process stops"), ("R", "Renew lending term")], out);
}

fn redraw() {
    with(|d| {
        let Some(mut screen) = d.screen.take() else { return };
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
        out.line(Line::styled(format!("  {}", d.message), Style::new().fg(if d.failed { RED } else { GREEN })));
        news(d, &mut out);
        screen.draw(|frame| {
            let area = frame.area();
            for (line, x, width, key) in out.hits.drain(..) {
                if (line as u16) < area.height && x < area.width {
                    term::hit(Rect::new(area.x + x, area.y + line as u16, width.min(area.width - x), 1), key);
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
            d.message = error.text().to_string();
            d.failed = true;
        }
    });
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
            let Some(id) = with(|d| d.market.as_ref().map(|m| m.id)) else { return Ok(()) };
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
    let Some(id) = with(|d| d.market.as_ref().map(|m| m.id)) else { return Ok(()) };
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
            let Some((id, interval, count, before)) = with(|d| d.market.as_ref().map(|m| (m.id, api::INTERVALS[d.interval], ZOOMS[d.zoom], d.before.clone()))) else {
                return Ok(());
            };
            let page = match before.clone() {
                Some(cursor) => Page::before(count.min(100) as u32, cursor),
                None => Page::last(count.min(100) as u32),
            };
            let found = plugin().candles(id, interval, page).await?;
            with(|d| {
                if d.market.as_ref().map(|m| m.id) != Some(id) || api::INTERVALS[d.interval] != interval || d.before != before {
                    return;
                }
                d.older = found.page_info.has_previous_page.then(|| found.page_info.start_cursor.clone());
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
    let side = |bid: bool, yes: &str, no: &str| if bid { yes.to_string() } else { no.to_string() };
    let (rows, more_there): (Vec<OwnRow>, bool) = match kind {
        0 => {
            let found = plugin().orders(market, page).await?;
            (
                found
                    .nodes()
                    .map(|o| OwnRow {
                        cells: vec![o.pair.clone(), side(o.bid, "Buy", "Sell"), o.price.clone(), o.remaining.clone(), o.proceeds.clone(), o.status.clone()],
                        market: o.market,
                        side: o.bid,
                        ticks: o.price_ticks,
                        open: o.status == "open",
                        ..OwnRow::default()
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
                        cells: vec![s.pair.clone(), side(s.sell, "Sell stop", "Buy stop"), s.trigger.clone(), s.remaining.clone(), s.received.clone(), s.returned.clone(), s.status.clone()],
                        market: s.market,
                        side: s.sell,
                        ticks: s.trigger_ticks,
                        generation: s.generation,
                        open: s.status == "armed",
                        ..OwnRow::default()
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
                        cells: vec![l.pair.clone(), side(l.long, "Long", "Short"), l.price.clone(), l.owed.clone(), l.collateral.clone(), l.surplus.clone()],
                        market: l.market,
                        side: l.long,
                        ticks: l.price_ticks,
                        owned: l.units,
                        open: l.active,
                        ..OwnRow::default()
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
                    .map(|s| OwnRow { cells: vec![s.pair.clone(), side(s.base, "base vault", "quote vault"), s.worth.clone()], market: s.market, side: s.base, owned: s.shares, open: true, ..OwnRow::default() })
                    .collect(),
                found.page_info.has_next_page,
            )
        }
        _ => {
            let found = plugin().liquidity(market, page).await?;
            (
                found.nodes().map(|s| OwnRow { cells: vec![s.pair.clone(), "relay".to_string(), s.worth.clone()], market: s.market, owned: s.shares, open: true, ..OwnRow::default() }).collect(),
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
    let Some(tokens) = with(|d| (!d.user.is_empty()).then(|| d.market.as_ref().map_or(Vec::new(), |m| vec![m.base.id, m.quote.id]))) else { return Ok(()) };
    let found = plugin().funds(tokens).await?;
    with(|d| d.funds = found);
    Ok(())
}

/// The user's history: its newest rows, or the ones older than those shown.
async fn load_history(older: bool) -> Result<()> {
    if with(|d| d.user.is_empty()) {
        return Err(pcp::Error::new("Sign in to see your history."));
    }
    let after = with(|d| if older { d.history.as_ref().and_then(|h| h.older.clone()) } else { None });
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
        view.older = found.page_info.has_next_page.then(|| found.page_info.end_cursor.clone());
        view.rows.extend(found.edges.into_iter().map(|e| e.node));
    });
    Ok(())
}

/// The estimate of the ticket that is open, asked of the plugin (again).
async fn estimate() {
    let Some((draft, asked)) = with(|d| {
        d.ticket.as_mut().map(|t| {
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
                Err(error) => api::Estimate { problem: error.text().to_string(), ..api::Estimate::default() },
            });
        }
    });
    redraw();
}

/// Opens a ticket in place of the screen.
async fn open_ticket(mut ticket: ticket::Ticket) {
    if with(|d| d.user.is_empty()) {
        say(Err(pcp::Error::new("Sign in to trade: a ticket is sent as your account.")));
        return;
    }
    if matches!(ticket.kind.as_str(), "deposit" | "withdraw") {
        // The open market's quote token, until another number is typed.
        if let Some(token) = with(|d| d.market.as_ref().map(|m| m.quote.id)) {
            ticket.set("token", &token.to_string());
            ticket.focus = 1;
        }
    }
    term::client().hint(ticket.hint());
    with(|d| {
        d.message = String::new();
        d.failed = false;
        d.ticket = Some(ticket);
    });
    redraw();
    estimate().await;
}

fn applied(what: &str, receipt: &api::Receipt) -> String {
    if receipt.block > 0 {
        format!("{what}: applied in block {}. What it changed arrives from the chain.", receipt.block)
    } else {
        format!("{what}: applied. What it changed arrives from the chain.")
    }
}

/// One command, sent: its receipt said as "applied in block N", or the
/// service's own words for why not. Nothing shown changes from the reply.
async fn command(what: &str, sent: impl std::future::Future<Output = Result<api::Receipt>>) {
    if with(|d| std::mem::replace(&mut d.busy, true)) {
        return;
    }
    say(Ok(format!("{what}: sending…")));
    let result = sent.await;
    with(|d| d.busy = false);
    say(result.map(|receipt| applied(what, &receipt)));
}

/// Sends the ticket that is open. It stays open where it was refused.
async fn send_ticket() {
    let Some((draft, what)) = with(|d| {
        if d.busy {
            return None;
        }
        let ticket = d.ticket.as_mut()?;
        ticket.sending = true;
        d.busy = true;
        Some((ticket.draft(), ticket.estimate.as_ref().map(|e| e.action.clone()).filter(|a| !a.is_empty()).unwrap_or_else(|| "Ticket".to_string())))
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
    say(result.map(|receipt| applied(&what, &receipt)));
}

/// Everything the user's orders, liquidated loans and triggered stops
/// would pay, claimed: bounded stretches, one transaction each, until the
/// list was read to its end.
async fn collect() {
    if with(|d| std::mem::replace(&mut d.busy, true)) {
        return;
    }
    say(Ok("Collecting…".to_string()));
    let (mut cursor, mut looked, mut claimed, mut sent, mut last) = (String::new(), 0, 0, 0, 0);
    let mut result = Ok(());
    for _ in 0..25 {
        match plugin().settle_all(cursor.clone()).await {
            Ok(done) => {
                looked += done.looked_at;
                claimed += done.claimed;
                if let Some(receipt) = done.receipt {
                    sent += 1;
                    last = receipt.block;
                }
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
    say(result.map(|()| {
        let more = if cursor.is_empty() { "" } else { " More remain: e again." };
        if claimed == 0 {
            format!("Nothing to collect: looked at {looked} of your rows.{more}")
        } else {
            format!("Collected: {claimed} of {looked} rows claimed in {sent} transaction(s), the last applied in block {last}.{more}")
        }
    }));
}

/// A ticket about the open market, or words for why there is none.
async fn market_ticket(kind: &str, side: bool) {
    match with(|d| d.market.clone()) {
        Some(market) => open_ticket(ticket::Ticket::new(kind, side, Some(&market))).await,
        None => say(Err(pcp::Error::new("Open a market first (1)."))),
    }
}

/// What a key asks of the row of `mine` that is chosen.
async fn row_action(code: &str) {
    let Some((kind, row)) = with(|d| d.mine.get(d.chosen).cloned().map(|row| (d.kind, row))) else { return };
    match (kind, code) {
        (0, "c") => command("Cancel order", plugin().cancel(row.market, row.side, row.ticks)).await,
        (0, "s") => command("Settle order", plugin().settle(row.market, row.side, row.ticks)).await,
        (1, "c") if row.open => command("Cancel stop", plugin().cancel_stop(row.generation)).await,
        (1, "s") if !row.open => command("Claim stop", plugin().claim_stop(row.generation)).await,
        (2, "s") if !row.open => command("Claim surplus", plugin().claim(row.market, row.side, row.ticks)).await,
        (2, "p") | (3, "u") | (4, "u") => match plugin().market(row.market).await {
            Ok(market) => {
                let mut ticket = ticket::Ticket::new(["", "", "repay", "unlend", "remove_liquidity"][kind], row.side, Some(&market));
                ticket.ticks = row.ticks;
                ticket.owned = row.owned;
                open_ticket(ticket).await;
            }
            Err(error) => say(Err(error)),
        },
        _ => {}
    }
}

fn book_rows() -> u32 {
    with(|d| d.screen.as_ref().map_or(10, |s| (s.size().1 as u32).saturating_sub(9) / 2)).clamp(3, 20)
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

async fn open(id: u64) {
    say(Ok(format!("Opening market {id}…")));
    match plugin().open(id).await {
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
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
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
                    if let Some(hint) = with(|d| d.ticket.as_ref().map(|t| t.hint())) {
                        term::client().hint(hint);
                    }
                    redraw();
                    estimate().await;
                }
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
                    match typed.parse::<u64>() {
                        Ok(id) if id > 0 => open(id).await,
                        _ => say(Err(pcp::Error::new("a market is its number"))),
                    }
                }
                digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() && typed.len() < 19 => with(|d| {
                    if let Some(typed) = &mut d.typing {
                        typed.push_str(digit);
                    }
                }),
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
            "x" if tab != Tab::Markets && tab != Tab::Mine => return Ok(market_ticket("borrow", true).await),
            "b" if tab == Tab::Book || tab == Tab::Chart => return Ok(market_ticket("market", true).await),
            "s" if tab == Tab::Book || tab == Tab::Chart => return Ok(market_ticket("market", false).await),
            "Tab" => {
                let next = TABS[(TABS.iter().position(|(t, _, _)| *t == tab).unwrap_or(0) + 1) % TABS.len()].0;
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
                "Down" | "j" => with(|d| d.selected = (d.selected + 1).min(d.markets.len().saturating_sub(1))),
                "/" => with(|d| d.typing = Some(String::new())),
                "n" => return Ok(open_ticket(ticket::Ticket::new("create_market", false, None)).await),
                "m" => {
                    if let Err(error) = load_markets(true).await {
                        say(Err(error));
                    }
                }
                "Enter" => {
                    if let Some(id) = with(|d| d.markets.get(d.selected).map(|m| m.id)) {
                        open(id).await;
                    }
                }
                row if row.starts_with("row:") => {
                    if let Some(id) = row[4..].parse::<usize>().ok().and_then(|row| {
                        with(|d| {
                            d.selected = row.min(d.markets.len().saturating_sub(1));
                            d.markets.get(row).map(|m| m.id)
                        })
                    }) {
                        open(id).await;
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
                    // A level pointed at: a limit ticket at its price, on
                    // the side that trades against it (an offer is bought).
                    let found = with(|d| {
                        let ticks = level[8..].parse::<u64>().unwrap_or(0);
                        let level = d.bids.iter().chain(d.asks.iter()).find(|l| l.price_ticks == ticks).cloned();
                        level.zip(d.market.clone())
                    });
                    if let Some((level, market)) = found {
                        let mut ticket = ticket::Ticket::new("limit", !level.bid, Some(&market));
                        ticket.set("price", &level.price.replace(',', ""));
                        ticket.ticks = level.price_ticks;
                        ticket.focus = 1;
                        return Ok(open_ticket(ticket).await);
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
                        bar if bar.starts_with("bar:") => d.interval = bar[4..].parse::<usize>().unwrap_or(d.interval).min(api::INTERVALS.len() - 1),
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
                        own if own.starts_with("own:") => d.chosen = own[4..].parse::<usize>().unwrap_or(0).min(d.mine.len().saturating_sub(1)),
                        kind if kind.starts_with("kind:") => d.kind = kind[5..].parse::<usize>().unwrap_or(d.kind).min(KINDS.len() - 1),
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
                    let per = with(|d| history_page(d.screen.as_ref().map_or(30, |s| s.size().1 as usize)));
                    let read = with(|d| {
                        let Some(view) = &mut d.history else { return false };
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
                "d" => return Ok(open_ticket(ticket::Ticket::new("deposit", false, None)).await),
                "w" => return Ok(open_ticket(ticket::Ticket::new("withdraw", false, None)).await),
                "l" => return Ok(market_ticket("lend", false).await),
                "a" => return Ok(market_ticket("add_liquidity", false).await),
                "L" | "P" | "R" => match with(|d| d.market.as_ref().map(|m| m.id)) {
                    Some(market) => {
                        match code {
                            "L" => command("Process liquidations", plugin().liquidate(market, 64)).await,
                            "P" => command("Process stops", plugin().process(market)).await,
                            _ => command("Renew lending term", plugin().renew(market)).await,
                        }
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
    async fn market_changed(&self, market: u64) -> Result<()> {
        // What the plugin holds of the open market changed: shown from it.
        // A ticket's estimate is of the market as it now is.
        if with(|d| d.ticket.as_ref().is_some_and(|t| t.market == market && !t.sending)) {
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
