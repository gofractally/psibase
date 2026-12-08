//! Resources on a terminal: `vserver`'s `/cli.view.wasm`.
//!
//! The user's fuel (what the network bills every transaction from): how
//! much there is, of how much, whether the client refills it, and the two
//! things a user does about it: fill it now, and say what it is kept at.
//! Below that: what the network charges now for network use, CPU time and
//! storage, and what the user's last transactions cost (the statement the
//! plugin keeps on this device from the service's billing events).
//! `d` opens DISK (gofractally/psibase#2445): what the network's disk is
//! allocated to, the price of a megabyte now in its three parts (the
//! curve's price, the network's surge, the user's own surge), the user's
//! reservation and what giving it back pays, and reserving disk and giving
//! it back. Every figure there is the plugin's own text, the same the web
//! page shows.
//! It asks its own app's plugin; what it shows is read when the view is
//! opened, after each command, and on `r` (the service emits no event
//! for fuel being used, so nothing here is live).

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

/// The plugin's records of disk, as it declares them: its own source.
#[path = "../../client-plugin/src/disk.rs"]
#[allow(dead_code)]
mod disk;

/// The plugin's `Fuel`, as it packs it. (Declared again here: the plugin
/// is a module of its own and has no separate interface crate yet.)
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack)]
struct Fuel {
    enabled: bool,
    token: u32,
    balance: String,
    balance_text: String,
    capacity: String,
    capacity_text: String,
    threshold_percent: u32,
    /// Of the balance: the credit transactions are charged to, and what
    /// waits in the fuel escrow to be taken into it.
    credit: String,
    credit_text: String,
    waiting: String,
    waiting_text: String,
}

/// The plugin's `Prices`, as it packs it.
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack)]
struct Prices {
    net_unit: u64,
    net_price: u64,
    net_usage_pct: String,
    cpu_unit: u64,
    cpu_price: u64,
    cpu_usage_pct: String,
    disk_kib: String,
    disk_usage_pct: String,
}

/// The plugin's `Charge`, as it packs it: what one transaction cost.
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack)]
struct Charge {
    account: u64,
    newest_first: u64,
    block: u32,
    reserve: bool,
    net_bytes: u64,
    cpu_ns: u64,
    disk_bytes: i64,
    net_cost: u64,
    cpu_cost: u64,
    disk_cost: i64,
    cost: i64,
    credit: u64,
}

/// How many of the last charges are shown.
const CHARGES: u32 = 8;

/// An amount of the billing token's smallest unit, written with the
/// token's decimals (as many as the capacity's text has).
fn written(units: i64, decimals: usize) -> String {
    let sign = if units < 0 { "-" } else { "" };
    let digits = format!("{:0>width$}", units.unsigned_abs(), width = decimals + 1);
    let (whole, fraction) = digits.split_at(digits.len() - decimals);
    match decimals {
        0 => format!("{sign}{whole}"),
        _ => format!("{sign}{whole}.{fraction}"),
    }
}

/// A count of bytes or of nanoseconds as a person reads it.
fn amount(n: u64, units: &[(&str, u64)]) -> String {
    let (name, size) = units.iter().rev().find(|(_, size)| n >= *size).copied().unwrap_or(units[0]);
    match size {
        1 => format!("{n} {name}"),
        _ => format!("{}.{} {name}", n / size, n % size * 10 / size),
    }
}
const BYTES: &[(&str, u64)] = &[("B", 1), ("KiB", 1 << 10), ("MiB", 1 << 20), ("GiB", 1 << 30)];
const TIME: &[(&str, u64)] = &[("ns", 1), ("µs", 1_000), ("ms", 1_000_000), ("s", 1_000_000_000)];

#[derive(Default)]
struct Page {
    screen: Option<Screen>,
    fuel: Option<Fuel>,
    /// What the network charges now; none: not read, or it does not say.
    prices: Option<Prices>,
    /// The user's last charges, newest first.
    charges: Vec<Charge>,
    /// Setting what it is kept at: the threshold and the capacity, and which is typed into.
    edit: Option<([String; 2], usize)>,
    /// The Disk screen, while it is open.
    disk: Option<DiskScreen>,
    message: String,
    failed: bool,
}

/// What the Disk screen is taking an amount for.
#[derive(Clone, Copy, PartialEq)]
enum Asking {
    Reserve,
    GiveBack,
}

#[derive(Default)]
struct DiskScreen {
    overview: Option<disk::Overview>,
    /// The user's disk; none: nobody is signed in (or it could not be read).
    holding: Option<disk::Holding>,
    /// The price of one megabyte now, for the user.
    one: Option<disk::Quote>,
    /// An amount is being typed: for what, the megabytes typed, their quote.
    asking: Option<(Asking, String, Option<disk::Quote>)>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page::default());
}

fn with<R>(f: impl FnOnce(&mut Page) -> R) -> R {
    PAGE.with(|p| f(&mut p.borrow_mut()))
}

/// A call of the app's own plugin: the only thing a view may call.
async fn ask<T: psio::pssz::PsszUnpack<psio::Pssz> + psio::pssz::PsszPack<psio::Pssz>>(method: &str, args: Vec<u8>) -> Result<T> {
    // (Filling asks the user: no limit of this view's on that.)
    let bytes = Remote::to(host::service()).timeout(0).call_raw(method, args).await?;
    psio::from_pssz::<T>(&bytes).map_err(|e| pcp::Error::new(format!("{method}: {e}")))
}

const HINT: &str = "f fill it now   t what it is kept at   d disk   r read again   Esc leave";
const DISK_HINT: &str = "b reserve disk   g give disk back   r read again   Esc back";
const AMOUNT_HINT: &str = "type megabytes   Enter send   Esc cancel";
const EDIT_HINT: &str = "Tab the other field   Enter save   Esc cancel";

/// The Disk screen's lines, the rows that take a click, and the cursor.
fn disk_lines(d: &DiskScreen, signed_in: bool) -> (Vec<Line<'static>>, Vec<(usize, &'static str)>, Option<(u16, u16)>) {
    let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut lines = vec![Line::styled("Disk", head), Line::from("")];
    let (mut hits, mut cursor) = (Vec::new(), None);
    let Some(o) = &d.overview else {
        lines.push(Line::styled("  …", dim));
        return (lines, hits, cursor);
    };
    if !o.billing {
        lines.push(Line::from("  This network does not bill: disk has no price, and none is sold or reserved."));
        return (lines, hits, cursor);
    }
    lines.push(Line::styled("The network's disk", head));
    lines.push(Line::from(format!("  {}% of {} is allocated", o.allocated_pct, o.capacity_text)));
    lines.push(Line::styled(format!("  in use {}  ·  reserved {}  ·  system, unpaid {}  ·  left {}", o.in_use_text, o.reserved_text, o.system_text, o.left_text), dim));
    if o.pool > 0 {
        lines.push(Line::styled(format!("  {} was freed and waits to become the reservations of the accounts it is shared among", o.pool_text), dim));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled("The price of a megabyte now", head));
    match &d.one {
        Some(q) => {
            lines.push(Line::from(format!("  {:<16}{:>22}", "Curve", q.curve_text)));
            lines.push(Line::from(format!("  {:<16}{:>22}   {}", "Network surge", q.network_surge_text, if o.surge_on { format!("{} on top of the curve's price", o.surge_pct) } else { "none now".to_string() })));
            lines.push(Line::from(format!("  {:<16}{:>22}", "Your surge", if signed_in { q.account_surge_text.clone() } else { "sign in to see".to_string() })));
            lines.push(Line::styled(format!("  {:<16}{:>22}", "In all, about", q.total_text), bold));
        }
        None => {
            lines.push(Line::from(format!("  {:<16}{:>22}", "Curve", o.spot_text)));
            lines.push(Line::from(format!("  {:<16}{:>22}", "Network surge", o.surge_text)));
        }
    }
    lines.push(Line::styled(format!("  The index ({} average of the curve's price) is {}. A surge fee is never returned.", o.index_window, o.index_text), dim));
    lines.push(Line::from(""));
    lines.push(Line::styled("Your disk", head));
    match &d.holding {
        None => lines.push(Line::from(if signed_in { "  …" } else { "  Sign in to see the disk you use and hold reserved." })),
        Some(h) => {
            lines.push(Line::from(format!(
                "  Reserved  {:>12}{}",
                h.reserved_text,
                if h.avg_cost_text.is_empty() { String::new() } else { format!("   average cost {}", h.avg_cost_text) }
            )));
            lines.push(Line::from(format!("  In use    {:>12}", h.in_use_text)));
            if h.waiting > 0 {
                lines.push(Line::from(format!("  Waiting   {:>12}   your share of freed disk: becomes reserved with your next transaction", h.waiting_text)));
            }
            lines.push(Line::from(format!("  Giving all of the reservation back pays {} now.", h.give_back_text)));
            lines.push(Line::styled(format!("  That is your average cost less {}, never more than the curve releases: a rise in the price adds nothing.", h.give_back_fee_pct), dim));
            lines.push(Line::styled(
                match h.cost_in_use_per_mb_text.is_empty() {
                    true => "  Disk you free returns to your reservation at what it cost you. No tokens are paid.".to_string(),
                    false => format!("  Your disk in use cost {} ({}): disk you free returns to your reservation at that. No tokens are paid.", h.cost_in_use_text, h.cost_in_use_per_mb_text),
                },
                dim,
            ));
            lines.push(Line::from(""));
            match &d.asking {
                None => {
                    hits.push((lines.len(), "b"));
                    lines.push(Line::styled("  b   Reserve disk", bold));
                    hits.push((lines.len(), "g"));
                    lines.push(Line::styled("  g   Give disk back", bold));
                }
                Some((what, typed, quote)) => {
                    let ask = match what {
                        Asking::Reserve => "  Reserve how many MB?    ",
                        Asking::GiveBack => "  Give back how many MB?  ",
                    };
                    cursor = Some(((ask.chars().count() + typed.chars().count()) as u16, lines.len() as u16));
                    lines.push(Line::styled(format!("{ask}{typed}"), bold));
                    match (what, quote) {
                        (_, None) => lines.push(Line::styled("    megabytes, as a number: 64, or 0.5", dim)),
                        (Asking::Reserve, Some(q)) => {
                            lines.push(Line::from(format!("    {:<18}{:>22}", "Curve", q.curve_text)));
                            lines.push(Line::from(format!("    {:<18}{:>22}", "Network surge", q.network_surge_text)));
                            lines.push(Line::from(format!("    {:<18}{:>22}", "Your surge", q.account_surge_text)));
                            lines.push(Line::styled(format!("    {:<18}{:>22}", "You pay, about", q.total_text), bold));
                            lines.push(Line::styled(format!("    Giving these {} back straight away would pay about {}. The surge fee is not returned.", q.disk_text, q.back_text), dim));
                            lines.push(Line::styled(format!("    {}", q.estimate), dim));
                        }
                        (Asking::GiveBack, Some(q)) => {
                            if q.give_back_bytes < q.bytes {
                                lines.push(Line::styled(format!("    You hold {} reserved: that is the most you can give back.", q.give_back_disk_text), Style::new().fg(Color::LightRed)));
                            }
                            lines.push(Line::styled(format!("    {:<22}{:>22}", "You are paid, about", q.give_back_text), bold));
                            lines.push(Line::from(format!("    {:<22}{:>22}", "The network keeps", q.give_back_fee_text)));
                            lines.push(Line::styled(format!("    {}", q.estimate), dim));
                        }
                    }
                }
            }
        }
    }
    (lines, hits, cursor)
}

fn redraw() {
    with(|p| {
        let Some(mut screen) = p.screen.take() else { return };
        if let Some(d) = &p.disk {
            let (mut lines, hits, cursor) = disk_lines(d, !host::user().is_empty());
            lines.push(Line::from(""));
            lines.push(Line::styled(format!("  {}", p.message), Style::new().fg(if p.failed { Color::LightRed } else { Color::Green })));
            screen.draw(|frame| {
                let area = frame.area();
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
            p.screen = Some(screen);
            return;
        }
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let dim = Style::new().fg(Color::DarkGray);
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let mut lines = vec![Line::styled("Your resources", head), Line::from("")];
        let mut hits: Vec<(usize, &str)> = Vec::new();
        let mut cursor = None;
        match &p.fuel {
            None => lines.push(Line::styled("  …", dim)),
            Some(fuel) if !fuel.enabled => lines.push(Line::from("  This network does not bill: there is no fuel to keep.")),
            Some(fuel) => {
                let (balance, capacity): (u64, u64) = (fuel.balance.parse().unwrap_or(0), fuel.capacity.parse().unwrap_or(0));
                let percent = if capacity == 0 { 0 } else { (balance as u128 * 100 / capacity as u128).min(100) as usize };
                let filled = percent * 40 / 100;
                lines.push(Line::from(format!("  Fuel   {} of {}   (token #{})", fuel.balance_text, fuel.capacity_text, fuel.token)));
                lines.push(Line::styled(
                    format!("  [{}{}] {percent}%", "█".repeat(filled), "·".repeat(40 - filled)),
                    Style::new().fg(if percent < 10 { Color::LightRed } else { Color::Green }),
                ));
                // Where it is (gofractally/psibase#2408): the credit is what
                // transactions are charged to; what was bought since waits.
                lines.push(Line::styled(
                    if fuel.waiting == "0" || fuel.waiting.is_empty() {
                        format!("  All of it is your credit with the resource service ({}).", fuel.credit_text)
                    } else {
                        format!("  {} is your credit; {} waits in your fuel escrow to be taken into it.", fuel.credit_text, fuel.waiting_text)
                    },
                    dim,
                ));
                lines.push(Line::from(""));
                lines.push(Line::from("  Every transaction you send is paid for from your credit, in the network's token."));
                lines.push(Line::from(match fuel.threshold_percent {
                    0 => "  It is NOT refilled for you: when it is used up, your transactions are refused.".to_string(),
                    t => format!("  When it is below {t}% this client refills it from your balance, in the transaction that needs it."),
                }));
                lines.push(Line::from(""));
                match &p.edit {
                    Some((fields, focus)) => {
                        lines.push(Line::from(format!("  Refill when below (percent, 0: never)   {}", fields[0])));
                        lines.push(Line::from(format!("  Fill it to (the capacity)               {}", fields[1])));
                        cursor = Some((42 + fields[*focus].chars().count() as u16, (lines.len() - 2 + *focus) as u16));
                    }
                    None => {
                        hits.push((lines.len(), "f"));
                        lines.push(Line::styled("  f   Fill it now, from your balance", bold));
                        hits.push((lines.len(), "t"));
                        lines.push(Line::styled("  t   Change when it is refilled, and how full", bold));
                        hits.push((lines.len(), "d"));
                        lines.push(Line::styled("  d   Disk: its price, what you hold reserved, reserve and give back", bold));
                    }
                }
                // The token's decimals, as the capacity is written.
                let decimals = fuel.capacity_text.split_once('.').map_or(0, |(_, fraction)| fraction.len());
                if let Some(prices) = &p.prices {
                    lines.push(Line::from(""));
                    lines.push(Line::styled("What the network charges now", head));
                    let per = |price: u64, unit: u64, units: &[(&str, u64)]| format!("{} per {}", written(price as i64, decimals), amount(unit.max(1), units));
                    lines.push(Line::from(format!("  Network   {:<28} in use {}%", per(prices.net_price, (prices.net_unit / 8).max(1), BYTES), prices.net_usage_pct)));
                    lines.push(Line::from(format!("  CPU       {:<28} in use {}%", per(prices.cpu_price, prices.cpu_unit, TIME), prices.cpu_usage_pct)));
                    lines.push(Line::from(format!("  Storage   {:<28} taken  {}%", format!("{} per 1.0 KiB", prices.disk_kib), prices.disk_usage_pct)));
                }
                if p.edit.is_none() {
                    lines.push(Line::from(""));
                    lines.push(Line::styled("Your last transactions", head));
                    if p.charges.is_empty() {
                        lines.push(Line::styled("  None yet on this device: a charge is listed as the service says it, from now on.", dim));
                    } else {
                        lines.push(Line::styled(format!("  {:>9}  {:>10}  {:>10}  {:>11}  {:>12}  {:>14}", "block", "network", "CPU", "storage", "cost", "credit left"), dim));
                    }
                    for charge in &p.charges {
                        let disk = match charge.disk_bytes < 0 {
                            true => format!("-{}", amount(charge.disk_bytes.unsigned_abs(), BYTES)),
                            false => amount(charge.disk_bytes as u64, BYTES),
                        };
                        lines.push(Line::from(format!(
                            "  {:>9}  {:>10}  {:>10}  {:>11}  {:>12}  {:>14}",
                            format!("#{}", charge.block),
                            amount(charge.net_bytes, BYTES),
                            amount(charge.cpu_ns, TIME),
                            disk,
                            written(charge.cost, decimals),
                            written(charge.credit as i64, decimals),
                        )));
                    }
                }
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::styled(format!("  {}", p.message), Style::new().fg(if p.failed { Color::LightRed } else { Color::Green })));
        screen.draw(|frame| {
            let area = frame.area();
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
        p.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|p| match result {
        Ok(text) => {
            p.message = text;
            p.failed = false;
        }
        Err(error) => {
            p.message = match error.kind() {
                pcp::kind::OUT_OF_FUEL => format!("Out of fuel: {}", error.text()),
                pcp::kind::DECLINED => "Not done: you did not approve it.".to_string(),
                _ => error.text().to_string(),
            };
            p.failed = true;
        }
    });
    redraw();
}

async fn reload() {
    match ask::<Fuel>("fuel", psio::to_pssz(&())).await {
        Ok(fuel) => with(|p| p.fuel = Some(fuel)),
        Err(error) => say(Err(error)),
    }
    redraw();
    // The prices and the statement: shown where they are had, and no
    // failure of theirs takes the fuel off the screen.
    let prices = ask::<Prices>("prices", psio::to_pssz(&())).await.ok();
    let charges = ask::<Vec<Charge>>("statement", psio::to_pssz(&(CHARGES,))).await.unwrap_or_default();
    with(|p| {
        p.prices = prices;
        p.charges = charges;
    });
    redraw();
}

/// Reads the Disk screen: the network's part, then the user's.
async fn reload_disk() {
    match ask::<disk::Overview>("overview", psio::to_pssz(&())).await {
        Ok(overview) => with(|p| {
            if let Some(d) = &mut p.disk {
                d.overview = Some(overview);
            }
        }),
        Err(error) => say(Err(error)),
    }
    redraw();
    if !with(|p| p.disk.as_ref().and_then(|d| d.overview.as_ref()).is_some_and(|o| o.billing)) {
        return;
    }
    let one = ask::<disk::Quote>("quote", psio::to_pssz(&(disk::MB,))).await.ok();
    let holding = match host::user().is_empty() {
        true => None,
        false => ask::<disk::Holding>("holding", psio::to_pssz(&())).await.ok(),
    };
    with(|p| {
        if let Some(d) = &mut p.disk {
            d.one = one;
            d.holding = holding;
        }
    });
    redraw();
}

/// The quote for what is typed, if it is an amount.
async fn requote() {
    let Some(typed) = with(|p| p.disk.as_ref().and_then(|d| d.asking.as_ref().map(|(_, typed, _)| typed.clone()))) else { return };
    let quote = match disk::bytes_of(&typed) {
        Some(bytes) => ask::<disk::Quote>("quote", psio::to_pssz(&(bytes,))).await.ok(),
        None => None,
    };
    with(|p| {
        if let Some((_, now, slot)) = p.disk.as_mut().and_then(|d| d.asking.as_mut()) {
            // (An answer to what was typed before is dropped.)
            if *now == typed {
                *slot = quote;
            }
        }
    });
    redraw();
}

/// A key on the Disk screen.
async fn disk_key(key: Key) {
    let code = key.code.as_str();
    if let Some((what, typed)) = with(|p| p.disk.as_ref().and_then(|d| d.asking.as_ref().map(|(what, typed, _)| (*what, typed.clone())))) {
        fn asking(p: &mut Page) -> Option<&mut (Asking, String, Option<disk::Quote>)> {
            p.disk.as_mut().and_then(|d| d.asking.as_mut())
        }
        match code {
            "Esc" => with(|p| {
                if let Some(d) = &mut p.disk {
                    d.asking = None;
                }
            }),
            "Enter" => {
                let Some(bytes) = disk::bytes_of(&typed) else {
                    say(Err(pcp::Error::new("An amount is megabytes, as a number: 64, or 0.5.")));
                    return;
                };
                let (method, done) = match what {
                    Asking::Reserve => ("reserve", "Reserved"),
                    Asking::GiveBack => ("give_back", "Given back"),
                };
                say(Ok("Waiting for the network…".to_string()));
                let result = ask::<String>(method, psio::to_pssz(&(bytes,))).await;
                let sent = result.is_ok();
                say(result.map(|id| format!("{done} {}  ·  transaction {}…", disk::disk(bytes), id.chars().take(12).collect::<String>())));
                if sent {
                    with(|p| {
                        if let Some(d) = &mut p.disk {
                            d.asking = None;
                        }
                    });
                    reload_disk().await;
                }
            }
            "Backspace" => {
                with(|p| {
                    if let Some((_, typed, _)) = asking(p) {
                        typed.pop();
                    }
                });
                requote().await;
            }
            c if c.len() == 1 && (c.as_bytes()[0].is_ascii_digit() || c == ".") && !key.ctrl => {
                with(|p| {
                    if let Some((_, typed, _)) = asking(p) {
                        typed.push_str(c);
                    }
                });
                requote().await;
            }
            _ => {}
        }
        term::client().hint(with(|p| if p.disk.as_ref().is_some_and(|d| d.asking.is_some()) { AMOUNT_HINT } else { DISK_HINT }).to_string());
        redraw();
        return;
    }
    match code {
        "Esc" | "q" => {
            with(|p| p.disk = None);
            term::client().hint(HINT.to_string());
            say(Ok(String::new()));
            reload().await;
            return;
        }
        "r" => {
            say(Ok(String::new()));
            reload_disk().await;
        }
        "b" | "g" => {
            let what = if code == "b" { Asking::Reserve } else { Asking::GiveBack };
            let open = with(|p| match &mut p.disk {
                Some(d) if d.holding.is_some() => {
                    d.asking = Some((what, "1".to_string(), None));
                    true
                }
                _ => false,
            });
            if open {
                term::client().hint(AMOUNT_HINT.to_string());
                say(Ok(String::new()));
                requote().await;
            }
        }
        _ => {}
    }
    redraw();
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|p| match &mut p.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                p.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            reload().await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        if with(|p| p.disk.is_some()) {
            disk_key(key).await;
            return Ok(());
        }
        let code = key.code.as_str();
        if with(|p| p.edit.is_some()) {
            match code {
                "Esc" => with(|p| p.edit = None),
                "Tab" | "Up" | "Down" | "BackTab" => with(|p| {
                    if let Some((_, focus)) = &mut p.edit {
                        *focus = 1 - *focus;
                    }
                }),
                "Enter" => {
                    let Some((fields, _)) = with(|p| p.edit.take()) else { return Ok(()) };
                    let [threshold, capacity] = fields;
                    let result = match threshold.trim().parse::<u32>() {
                        Ok(threshold) => ask::<String>("set_auto_fill", psio::to_pssz(&(threshold, capacity))).await,
                        Err(_) => Err(pcp::Error::new("a threshold is a number from 0 to 100")),
                    };
                    say(result.map(|id| format!("Saved  ·  transaction {}…", id.chars().take(12).collect::<String>())));
                    reload().await;
                }
                "Backspace" => with(|p| {
                    if let Some((fields, focus)) = &mut p.edit {
                        fields[*focus].pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|p| {
                    if let Some((fields, focus)) = &mut p.edit {
                        fields[*focus].push_str(c);
                    }
                }),
                _ => {}
            }
            term::client().hint(with(|p| if p.edit.is_some() { EDIT_HINT } else { HINT }).to_string());
            redraw();
            return Ok(());
        }
        match code {
            // The top level: Esc leaves (the client shows the landing page).
            "Esc" | "q" => term::client().quit(),
            "r" => {
                say(Ok(String::new()));
                reload().await;
            }
            "f" => {
                say(Ok("Filling…".to_string()));
                let result = ask::<String>("fill", psio::to_pssz(&())).await;
                say(result.map(|id| match id.is_empty() {
                    true => "Nothing to fill: it is full, or you hold none of the network's token.".to_string(),
                    false => format!("Filled  ·  transaction {}…", id.chars().take(12).collect::<String>()),
                }));
                reload().await;
            }
            "d" => {
                with(|p| p.disk = Some(DiskScreen::default()));
                term::client().hint(DISK_HINT.to_string());
                say(Ok(String::new()));
                reload_disk().await;
            }
            "t" => {
                with(|p| {
                    if let Some(fuel) = p.fuel.as_ref().filter(|f| f.enabled) {
                        p.edit = Some(([fuel.threshold_percent.to_string(), fuel.capacity_text.clone()], 0));
                    }
                });
                term::client().hint(with(|p| if p.edit.is_some() { EDIT_HINT } else { HINT }).to_string());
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
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
