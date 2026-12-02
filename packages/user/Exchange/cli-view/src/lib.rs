//! The exchange on a terminal: `exchange`'s `/cli.view.wasm`.
//!
//! Four screens: the markets; one market's book with its last executions;
//! its bars as a chart of characters; and what is the user's own (orders,
//! stops, loans, lending, liquidity). It draws what its app's plugin
//! answers and holds no arithmetic: every amount and price shown is the
//! plugin's text. It reads when a screen opens, when the plugin says what
//! it holds changed, and when the user asks (`r`); nothing polls.
//!
//! Every key has a region to point at: the tabs, a market's row, a
//! level's row, the chart's controls.

pub mod chart;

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
}

const TABS: [(Tab, &str, &str); 4] = [(Tab::Markets, "1", "Markets"), (Tab::Book, "2", "Book"), (Tab::Chart, "3", "Chart"), (Tab::Mine, "4", "Mine")];
/// What is the user's own, as the fourth screen lists it.
const KINDS: [&str; 5] = ["Orders", "Stops", "Loans", "Lending", "Liquidity"];
/// How many bars the chart shows at each zoom.
const ZOOMS: [usize; 4] = [30, 60, 120, 200];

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
    mine: Vec<Vec<String>>,
    more_mine: bool,
    /// A market's number being typed.
    typing: Option<String>,
    message: String,
    failed: bool,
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
        Tab::Markets => "↑↓ a market   Enter open   / by number   m more   r read again   Esc leave",
        Tab::Book => "1-4 screens   r read again   m more depth   Esc markets",
        Tab::Chart => "[ ] bar length   - + zoom   < older   > latest   r read again   Esc markets",
        Tab::Mine => "← → what   m more   r read again   Esc markets",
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

const GREEN: Color = Color::Green;
const RED: Color = Color::LightRed;

fn head() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// What is drawn: lines, and the regions that stand for keys (line,
/// column, width, key).
#[derive(Default)]
struct Drawing {
    lines: Vec<Line<'static>>,
    hits: Vec<(usize, u16, u16, String)>,
}

impl Drawing {
    fn line(&mut self, line: Line<'static>) {
        self.lines.push(line);
    }
    /// A whole line that stands for a key.
    fn row(&mut self, line: Line<'static>, key: impl Into<String>) {
        self.hits.push((self.lines.len(), 0, u16::MAX, key.into()));
        self.lines.push(line);
    }
    /// A line of pieces, each with the key it stands for (empty: none).
    fn pieces(&mut self, pieces: Vec<(String, Style, &str)>) {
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
        pieces.push((format!(" {key} {name} "), style, key));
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
    for row in &d.mine {
        out.line(Line::from(format!("  {}", cells(row))));
    }
    if d.more_mine {
        out.row(Line::styled("  and more (m)", dim()), "m");
    }
}

fn redraw() {
    with(|d| {
        let Some(mut screen) = d.screen.take() else { return };
        let (cols, rows) = screen.size();
        let mut out = Drawing::default();
        tabs(d, &mut out);
        match d.tab {
            Tab::Markets => markets(d, &mut out),
            Tab::Book => book(d, rows as usize, &mut out),
            Tab::Chart => bars(d, cols as usize, rows as usize, &mut out),
            Tab::Mine => mine(d, cols as usize, &mut out),
        }
        out.line(Line::from(""));
        out.line(Line::styled(format!("  {}", d.message), Style::new().fg(if d.failed { RED } else { GREEN })));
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
    let (rows, more_there): (Vec<Vec<String>>, bool) = match kind {
        0 => {
            let found = plugin().orders(market, page).await?;
            (found.nodes().map(|o| vec![o.pair.clone(), side(o.bid, "Buy", "Sell"), o.price.clone(), o.remaining.clone(), o.proceeds.clone(), o.status.clone()]).collect(), found.page_info.has_next_page)
        }
        1 => {
            let found = plugin().stops(page).await?;
            (
                found.nodes().map(|s| vec![s.pair.clone(), side(s.sell, "Sell stop", "Buy stop"), s.trigger.clone(), s.remaining.clone(), s.received.clone(), s.returned.clone(), s.status.clone()]).collect(),
                found.page_info.has_next_page,
            )
        }
        2 => {
            let found = plugin().loans(market, page).await?;
            (found.nodes().map(|l| vec![l.pair.clone(), side(l.long, "Long", "Short"), l.price.clone(), l.owed.clone(), l.collateral.clone(), l.surplus.clone()]).collect(), found.page_info.has_next_page)
        }
        3 => {
            let found = plugin().lending(market, page).await?;
            (found.nodes().map(|s| vec![s.pair.clone(), side(s.base, "base vault", "quote vault"), s.worth.clone()]).collect(), found.page_info.has_next_page)
        }
        _ => {
            let found = plugin().liquidity(market, page).await?;
            (found.nodes().map(|s| vec![s.pair.clone(), "relay".to_string(), s.worth.clone()]).collect(), found.page_info.has_next_page)
        }
    };
    with(|d| {
        if d.kind == kind {
            d.mine = rows;
            d.more_mine = more_there;
        }
    });
    Ok(())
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
                    // A level pointed at: said, until orders are placed here.
                    let price = with(|d| {
                        let ticks = level[8..].parse::<u64>().unwrap_or(0);
                        d.bids.iter().chain(d.asks.iter()).find(|l| l.price_ticks == ticks).map(|l| (l.bid, l.price.clone(), l.size_text.clone()))
                    });
                    if let Some((bid, price, size)) = price {
                        say(Ok(format!("{} {size} at {price}", if bid { "Bids for" } else { "Offers of" })));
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
                        "Left" | "h" => d.kind = d.kind.saturating_sub(1),
                        "Right" | "l" => d.kind = (d.kind + 1).min(KINDS.len() - 1),
                        kind if kind.starts_with("kind:") => d.kind = kind[5..].parse::<usize>().unwrap_or(d.kind).min(KINDS.len() - 1),
                        _ => {}
                    }
                    if before != d.kind {
                        d.mine.clear();
                        d.more_mine = false;
                    }
                    before != d.kind
                });
                if changed || code == "m" {
                    redraw();
                    if let Err(error) = load_mine(code == "m").await {
                        say(Err(error));
                    }
                }
            }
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

    async fn funds_changed(&self, _token: u32) -> Result<()> {
        // No screen shows a trading balance yet.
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
