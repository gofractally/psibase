//! Resources on a terminal: `vserver`'s `/cli.view.wasm`.
//!
//! The user's fuel (what the network bills every transaction from): how
//! much there is, of how much, whether the client refills it, and the two
//! things a user does about it: fill it now, and say what it is kept at.
//! Below that: what the network charges now for network use, CPU time and
//! storage, and what the user's last transactions cost (the statement the
//! plugin keeps on this device from the service's billing events).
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
    message: String,
    failed: bool,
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

const HINT: &str = "f fill it now   t what it is kept at   r read again   Esc leave";
const EDIT_HINT: &str = "Tab the other field   Enter save   Esc cancel";

fn redraw() {
    with(|p| {
        let Some(mut screen) = p.screen.take() else { return };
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
                    }
                }
                // The token's decimals, as the capacity is written.
                let decimals = fuel.capacity_text.split_once('.').map_or(0, |(_, fraction)| fraction.len());
                if let Some(prices) = &p.prices {
                    lines.push(Line::from(""));
                    lines.push(Line::styled("What the network charges now", head));
                    let per = |price: u64, unit: u64, units: &[(&str, u64)]| format!("{} per {}", written(price as i64, decimals), amount(unit.max(1), units));
                    lines.push(Line::from(format!("  Network   {:<28} in use {}%", per(prices.net_price, prices.net_unit, BYTES), prices.net_usage_pct)));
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
