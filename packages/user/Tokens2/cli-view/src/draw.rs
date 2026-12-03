//! Drawing: the wallet's state as a frame. Nothing here changes anything.

use crate::{Mode, Tab, Wallet, TABS};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState};
use ratatui::Frame;
use tokens2_client_api::{self as api, sync};

const DIM: Style = Style::new().fg(Color::DarkGray);
const HEAD: Style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
const PICK: Style = Style::new().add_modifier(Modifier::REVERSED);

/// How an ACCOUNT NAME is shown, everywhere in this view: `@name`, whole
/// and exact, in a colour and weight nothing else here has. Only for a
/// name the program knows to be an account's (a stamp, an address, the
/// signed-in user): NEVER for text a person or another app wrote (a memo
/// is shown as it is and is not searched for names).
pub const NAME: Style = Style::new().fg(Color::LightMagenta).add_modifier(Modifier::BOLD);

pub fn name(account: &str) -> Span<'static> {
    Span::styled(format!("@{account}"), NAME)
}

/// A tokens2 address in words, its accounts as names: "@bob", or "what
/// @exchange holds for @alice (type 16)".
fn place(address: &api::Address) -> Vec<Span<'static>> {
    let tag = match (address.tag.is_empty(), address.name.is_empty()) {
        (true, _) => String::new(),
        (false, false) => format!(" \"{}\"", address.name),
        (false, true) => format!(" tag {}", address.tag),
    };
    if address.is_own() {
        vec![name(&address.trustee)]
    } else if address.trustee == address.beneficiary {
        vec![name(&address.trustee), Span::raw(format!("'s own holding of type {}{tag}", address.kind))]
    } else {
        vec![
            Span::raw("what "),
            name(&address.trustee),
            Span::raw(" holds for "),
            name(&address.beneficiary),
            Span::raw(format!(" (type {}{tag})", address.kind)),
        ]
    }
}

/// A line of plain text and names: `says![ "  text ", name(x), " more" ]`.
macro_rules! says {
    ($($part:expr),* $(,)?) => {
        Line::from(vec![$(Span::from($part)),*])
    };
}


fn tab_title(w: &Wallet, tab: Tab) -> String {
    let summary = w.summary.as_ref();
    match tab {
        Tab::Balances => " 1 Balances ".to_string(),
        Tab::Waiting => match summary.map_or((0, false), |s| (s.waiting_for_me + s.waiting_from_me, s.more_waiting)) {
            (0, _) => " 2 Waiting ".to_string(),
            // Never a total the plugin does not have: "100+".
            (n, true) => format!(" 2 Waiting ({n}+) "),
            (n, false) => format!(" 2 Waiting ({n}) "),
        },
        Tab::Activity => " 3 Activity ".to_string(),
        Tab::Requests => match summary.map_or(0, |s| s.open_requests) {
            0 => " 4 Requests ".to_string(),
            n => format!(" 4 Requests ({n}) "),
        },
        Tab::Issuer => " 5 Issuer ".to_string(),
        Tab::Permissions => " 6 Permissions ".to_string(),
        Tab::Subs => " 7 Sub-accounts ".to_string(),
    }
}

/// The tab drawn at column `x` of the first row.
pub fn tab_at(w: &Wallet, x: u16) -> Option<Tab> {
    let mut start = 0u16;
    for tab in TABS {
        let width = tab_title(w, tab).chars().count() as u16;
        if x >= start && x < start + width {
            return Some(tab);
        }
        start += width + 1;
    }
    None
}

/// The first row of the shown list that is on screen (lists start at the
/// top until the selection passes the bottom).
pub fn first_row(_w: &Wallet) -> usize {
    0
}

fn state_words(state: &str) -> &'static str {
    match state {
        api::state::ACCEPT => "arrive",
        api::state::REJECT => "refused",
        _ => "wait for you",
    }
}

fn table<'a>(header: &[&'a str], rows: Vec<Row<'a>>, widths: &[Constraint]) -> Table<'a> {
    Table::new(rows, widths.to_vec())
        .header(Row::new(header.iter().map(|h| Cell::from(*h)).collect::<Vec<_>>()).style(HEAD))
        .row_highlight_style(PICK)
        .column_spacing(2)
}

fn right(text: &str) -> Cell<'static> {
    Cell::from(Line::from(text.to_string()).right_aligned())
}

fn list<T>(
    frame: &mut Frame,
    area: Rect,
    list: &crate::List<T>,
    empty: &str,
    table: Table,
) {
    if !list.loaded {
        frame.render_widget(Paragraph::new("  …").style(DIM), area);
        return;
    }
    if list.rows.is_empty() {
        frame.render_widget(Paragraph::new(format!("\n  {empty}")).style(DIM), area);
        return;
    }
    // Each row can be pointed at: `row:N` (the view's own word, which its
    // key handler takes as a press on that row).
    for row in 0..(list.rows.len() as u16).min(area.height.saturating_sub(1)) {
        psibase_client_plugin::term::hit(Rect::new(area.x, area.y + 1 + row, area.width, 1), format!("row:{row}"));
    }
    let mut state = TableState::default().with_selected(Some(list.selected));
    frame.render_stateful_widget(table, area, &mut state);
}

fn more<T>(list: &crate::List<T>) -> &'static str {
    if list.loading {
        "loading more…"
    } else if list.info.has_next_page {
        "↓ more below"
    } else {
        ""
    }
}

fn balances(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .balances
        .rows
        .iter()
        .map(|b| {
            Row::new(vec![
                Cell::from(b.token.label()).style(Style::new().add_modifier(Modifier::BOLD)),
                right(&b.amount),
                right(&b.held_for_me),
                right(&b.held_for_others),
                Cell::from(state_words(&b.state)),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(10),
        Constraint::Length(20),
        Constraint::Length(18),
        Constraint::Length(20),
        Constraint::Min(8),
    ];
    let header = ["TOKEN", "           SPENDABLE", "      HELD FOR YOU", " YOU HOLD FOR OTHERS", "DEPOSITS"];
    list(frame, area, &w.balances, "You hold no tokens yet.", table(&header, rows, &widths));
}

/// An account as it is shown: with its display name, where Profiles gave one.
fn person(w: &Wallet, account: &str) -> String {
    match w.names.get(account).filter(|name| !name.is_empty()) {
        Some(name) => format!("{account} ({name})"),
        None => account.to_string(),
    }
}

fn waiting(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .waiting
        .rows
        .iter()
        .map(|t| {
            let (way, who) = if t.incoming { ("for you, from", &t.creditor) } else { ("you sent to", &t.debitor) };
            Row::new(vec![
                Cell::from(way),
                Cell::from(person(w, who)),
                right(&t.amount),
                Cell::from(t.token.clone()),
                Cell::from(t.memo.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(14),
        Constraint::Length(26),
        Constraint::Length(18),
        Constraint::Length(8),
        Constraint::Min(4),
    ];
    let header = ["WAITS", "ACCOUNT", "            AMOUNT", "TOKEN", "MEMO"];
    list(frame, area, &w.waiting, "Nothing waits: no transfer to accept, none of yours unaccepted.", table(&header, rows, &widths));
}

fn activity(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .activity
        .rows
        .iter()
        .map(|a| {
            let (sign, colour) = match a.effect.as_str() {
                "incoming" => ("+", Color::Green),
                "outgoing" => ("-", Color::Red),
                _ => (" ", Color::Gray),
            };
            let with = match a.effect.as_str() {
                "incoming" => &a.from_holder,
                _ => &a.to_holder,
            };
            Row::new(vec![
                Cell::from(a.time.chars().take(19).collect::<String>().replace('T', " ")),
                Cell::from(a.kind.clone()),
                Cell::from(Line::from(format!("{sign}{}", a.amount)).right_aligned()).style(Style::new().fg(colour)),
                Cell::from(a.token.clone()),
                Cell::from(person(w, with)),
                Cell::from(a.memo.clone()),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(19),
        Constraint::Length(12),
        Constraint::Length(15),
        Constraint::Length(6),
        Constraint::Length(21),
        Constraint::Min(4),
    ];
    let header = ["WHEN", "WHAT", "         AMOUNT", "TOKEN", "WITH", "MEMO"];
    list(frame, area, &w.activity, "Nothing has happened yet.", table(&header, rows, &widths));
}

fn requests(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .requests
        .rows
        .iter()
        .map(|r| {
            let colour = match r.status.as_str() {
                api::status::CONFIRMED => Color::Green,
                api::status::FAILED => Color::Red,
                _ => Color::Yellow,
            };
            let outcome = if r.error.is_empty() {
                r.transaction.chars().take(16).collect()
            } else if r.kind == "unknown-outcome" {
                format!("no word came back; it may still have happened ({})", r.error)
            } else {
                r.error.clone()
            };
            Row::new(vec![
                Cell::from(format!("{}", r.id)),
                Cell::from(r.status.clone()).style(Style::new().fg(colour)),
                Cell::from(r.what.clone()),
                Cell::from(outcome),
            ])
        })
        .collect();
    let widths = [Constraint::Length(4), Constraint::Length(10), Constraint::Length(34), Constraint::Min(8)];
    let header = ["#", "STATUS", "WHAT YOU ASKED", "TRANSACTION, OR WHY NOT"];
    list(frame, area, &w.requests, "You have asked for nothing in this session.", table(&header, rows, &widths));
}

fn popup(frame: &mut Frame, area: Rect, width: u16, height: u16, title: &str) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    let height = height.min(area.height);
    let rect = Rect::new(
        area.x + (area.width.saturating_sub(width)) / 2,
        area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, rect);
    let block = Block::default().borders(Borders::ALL).title(title.to_string()).border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    inner
}

fn owned(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .owned
        .rows
        .iter()
        .map(|o| {
            let t = &o.token;
            Row::new(vec![
                Cell::from(t.label()).style(Style::new().add_modifier(Modifier::BOLD)),
                Cell::from(format!("#{}", t.id)),
                right(&t.issued),
                right(&t.max_issued),
                Cell::from(if t.unrecallable { "no" } else { "yes" }),
                Cell::from(if t.icon_hash.is_empty() { "—" } else { "yes" }),
                Cell::from(if o.ownership_pending { "offered to you: o accepts" } else { "yours" }),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(10),
        Constraint::Length(6),
        Constraint::Length(18),
        Constraint::Length(18),
        Constraint::Length(10),
        Constraint::Length(5),
        Constraint::Min(8),
    ];
    let header = ["TOKEN", "NUMBER", "            ISSUED", "           AT MOST", "RECALLABLE", "ICON", "OWNERSHIP"];
    let [tokens, symbols] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(area);
    list(frame, tokens, &w.owned, "You own no token. n makes one.", table(&header, rows, &widths));
    let free = match w.symbols.len() {
        0 => "  Your symbols on no token: none (y buys one for the token selected)".to_string(),
        _ => format!(
            "  Your symbols on no token: {}  (e puts one on the token selected)",
            w.symbols.iter().map(|s| s.symbol.to_uppercase()).collect::<Vec<_>>().join(", ")
        ),
    };
    frame.render_widget(Paragraph::new(free).style(DIM), symbols);
}

fn subs(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .subs
        .rows
        .iter()
        .map(|s| {
            Row::new(vec![
                Cell::from(if s.named { s.name.clone() } else { format!("{} (its tag is not a name)", s.name) }),
                Cell::from(s.token.clone()),
                right(&s.amount),
                Cell::from(if s.keep_when_empty { "stays when empty" } else { "gone when empty" }),
            ])
        })
        .collect();
    let widths = [Constraint::Length(34), Constraint::Length(8), Constraint::Length(16), Constraint::Min(16)];
    let header = ["SUB-ACCOUNT", "TOKEN", "          AMOUNT", ""];
    // (What is in a sub-account is yours and is NOT in the spendable
    // figure of Balances: it is counted there as held, once.)
    list(
        frame,
        area,
        &w.subs,
        "You have no sub-account. n sets an amount apart under a name: it is still yours, out of what you can spend by mistake.",
        table(&header, rows, &widths),
    );
}

fn permissions(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .permissions
        .rows
        .iter()
        .map(|p| {
            Row::new(vec![
                Cell::from(Line::from(match &p.to {
                    Some(to) => {
                        let mut spans = vec![name(&p.app), Span::raw(" → ")];
                        spans.extend(place(to));
                        spans
                    }
                    None => vec![name(&p.app)],
                })),
                Cell::from(p.token.clone()),
                right(&p.each),
                right(&p.total),
                Cell::from(format!("{} days", p.days)),
                right(&p.taken),
                right(&p.left),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(24),
        Constraint::Length(8),
        Constraint::Length(14),
        Constraint::Length(14),
        Constraint::Length(9),
        Constraint::Length(14),
        Constraint::Min(8),
    ];
    let header = ["APP", "TOKEN", "  EACH PAYMENT", "      IN TOTAL", "IN ANY", "         TAKEN", "LEFT FOR NOW"];
    // What waits for a decision, below the list.
    let area = if w.asked.is_empty() {
        area
    } else {
        let height = (w.asked.len() as u16 + 1).min(area.height / 2);
        let [above, below] = Layout::vertical([Constraint::Min(1), Constraint::Length(height)]).areas(area);
        let mut lines = vec![Line::styled("Waiting for your decision", HEAD)];
        for ask in &w.asked {
            lines.push(match ask.what.as_str() {
                api::what::BALANCES => says!["  ", name(&ask.app), " asks to see your balances   (r: decide)"],
                api::what::PAYMENT => {
                    says!["  ", name(&ask.origin), format!(" asks to move {} {}   (r: decide)", ask.amount.clone().unwrap_or_default(), ask.token)]
                }
                _ => says!["  ", name(&ask.app), format!(" asks to take payments in {}   (r: decide)", ask.token)],
            });
        }
        frame.render_widget(Paragraph::new(lines), below);
        above
    };
    list(
        frame,
        area,
        &w.permissions,
        "No app may take payments without asking. a lets one.",
        table(&header, rows, &widths),
    );
}

/// The approval screen. WHO ASKS is the largest thing on it and is on the
/// approve key; everything else is the request as the plugin recorded it.
fn asking(frame: &mut Frame, area: Rect, approval: &crate::Approval, w: &Wallet) {
    let ask = &approval.request;
    let (asker, app, token) = (ask.asker.as_str(), ask.sender.as_str(), approval.token.as_str());
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let key = |text: String| Span::styled(text, bold);
    // The name, in a box of its own, reversed: nothing else on the screen
    // is as large.
    let width = (asker.chars().count() as u16 + 12).min(area.width);
    let [banner, rest] = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(area);
    let boxed = Rect::new(banner.x + 1.min(banner.width.saturating_sub(width)), banner.y, width, 3);
    let block = Block::default().borders(Borders::ALL).border_style(NAME);
    let inner = block.inner(boxed);
    frame.render_widget(block, boxed);
    frame.render_widget(Paragraph::new(format!("@{asker}")).style(NAME.add_modifier(Modifier::REVERSED)).centered(), inner);

    let mut lines = Vec::new();
    let first = match ask.first_approved {
        Some(at) if !ask.first_time => {
            Line::from(vec![Span::styled("  You first approved ", DIM), name(asker), Span::styled(format!(" here on {}.", crate::day(at)), DIM)])
        }
        _ => says!["  You have not approved anything for ", name(asker), " on this device before."],
    };
    let via = (app != asker).then(|| says!["  The request was sent by the plugin of ", name(app), ", while you were in the app ", name(asker), "."]);
    match ask.what.as_str() {
        api::what::PAYMENT => {
            let me = ask.user.as_str();
            lines.push(Line::from(vec![name(asker), Span::styled(" asks the wallet to move your tokens", HEAD)]));
            lines.push(Line::from(""));
            lines.push(says!["  Pay     ", key(format!("{} {token}", ask.amount))]);
            let mut from = vec![Span::raw("  From    ")];
            if ask.from.is_own() && ask.from.trustee == me {
                from.extend([Span::raw("your balance ("), name(me), Span::raw(")")]);
            } else {
                from.extend(place(&ask.from));
            }
            lines.push(Line::from(from));
            let mut to = vec![Span::raw("  To      ")];
            to.extend(place(&ask.to));
            lines.push(Line::from(to));
            if !ask.memo.is_empty() {
                // As it was written: not a place where a name is marked.
                lines.push(Line::from(format!("  Memo    {}", ask.memo)));
            }
            lines.push(says!["  It is one step of a transaction ", name(asker), " is building: all of it happens, or none."]);
            lines.extend(via);
            if let Some(limits) = &ask.standing {
                lines.push(says![
                    "  ",
                    name(asker),
                    format!(
                        " also asks to do the like in future without asking: {} {token} a payment, {} {token} in any {} days.",
                        limits.each, limits.total, limits.days
                    )
                ]);
            }
            lines.push(Line::from(""));
            lines.push(first);
            if crate::CAUTION_FOR_A_KNOWN_REQUEST && ask.first_time {
                lines.push(Line::from(vec![
                    Span::styled("  Read the name before you approve: ", Style::new().fg(Color::Yellow)),
                    name(asker),
                    Span::styled(". Anyone can make an account with a name close to one you know.", Style::new().fg(Color::Yellow)),
                ]));
            }
            lines.push(Line::from(""));
            match &approval.limits {
                None => {
                    lines.push(says![key(format!("  a   Approve {} {token} for ", ask.amount)), name(asker)]);
                    lines.push(says![key("  f   Approve, and let ".to_string()), name(asker), key(" do the like in future (you set the limits)".to_string())]);
                }
                Some(form) => {
                    lines.push(Line::from(vec![Span::styled("  What ", HEAD), name(asker), Span::styled(" may pay there without asking, from now on:", HEAD)]));
                    let labels = [format!("At most, a payment ({token})"), format!("At most, in all ({token})"), "In any (days)".to_string()];
                    for (i, label) in labels.iter().enumerate() {
                        let cursor = if i == form.focus { "▏" } else { "" };
                        let style = if i == form.focus { bold } else { Style::new() };
                        lines.push(Line::styled(format!("  {} {label:<28} {}{cursor}", if i == form.focus { "›" } else { " " }, form.fields[i]), style));
                    }
                    lines.push(Line::from("  The wallet counts what is paid and refuses what is over. You take it back in Permissions."));
                    lines.push(says![key(format!("  Enter   Approve {} {token} and these limits for ", ask.amount)), name(asker)]);
                }
            }
        }
        api::what::BALANCES => {
            lines.push(Line::from(vec![name(app), Span::styled(" asks to see your balances", HEAD)]));
            lines.push(Line::from(""));
            lines.push(says!["  The app ", name(app), " asks the wallet which tokens you hold and how much of each."]);
            lines.push(Line::from("  It can read them whenever you use it; it cannot move anything."));
            lines.push(says!["  It asked while you were in the app ", name(asker), "."]);
            lines.push(Line::from(""));
            lines.push(Line::from("  The wallet remembers your answer on this device, either way:"));
            lines.push(says!["  ", name(app), " is not asked about again until you have the wallet forget it."]);
            lines.push(Line::from(""));
            lines.push(says![key("  a   Let ".to_string()), name(app), key(" see your balances".to_string())]);
        }
        api::what::PERMISSION => {
            let limits = ask.standing.clone().unwrap_or_default();
            lines.push(Line::from(vec![name(app), Span::styled(format!(" asks to take payments in {token}"), HEAD)]));
            lines.push(Line::from(""));
            lines.push(says!["  The app ", name(app), format!(" asks to take {token} from your balance without asking each time:")]);
            lines.push(Line::from(format!("    at most {} {token} a payment", limits.each)));
            lines.push(Line::from(format!("    at most {} {token} in any {} days", limits.total, limits.days)));
            lines.push(says!["  Payments go to the account ", name(app), " only. It asked while you were in the app ", name(asker), "."]);
            lines.push(Line::from(""));
            lines.push(Line::from("  The wallet counts what it takes and refuses what is over these limits."));
            lines.push(Line::from("  You can take this back here, in the wallet (Permissions), at any time."));
            lines.push(Line::from(""));
            lines.push(says![key("  a   Allow ".to_string()), name(app), key(" these payments".to_string())]);
        }
        // A kind this wallet does not know: never shown as a payment.
        _ => {
            lines.push(Line::from(vec![name(asker), Span::styled(" asks for something this wallet cannot show", HEAD)]));
            lines.push(Line::from(""));
            lines.push(Line::from("  It cannot be approved here. Update the wallet, or decline."));
            lines.extend(via);
            lines.push(Line::from(""));
        }
    }
    if approval.limits.is_none() {
        lines.push(Line::styled("  d   Decline", bold));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(format!("  {}", w.message), Style::new().fg(if w.failed { Color::LightRed } else { Color::Green })));
    // (A line too long for the screen goes on below, between words: a
    // name, which has no space in it, is never cut or split.)
    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), rest);
}

fn form(frame: &mut Frame, area: Rect, form: &crate::Form, w: &Wallet) {
    let label_width = form.labels.iter().map(|l| l.chars().count()).max().unwrap_or(6).max(6);
    let inner = popup(frame, area, 72, form.labels.len() as u16 + 4, &form.title);
    for (i, label) in form.labels.iter().enumerate() {
        if i as u16 >= inner.height {
            break;
        }
        let focused = i == form.focus;
        let line = Line::from(vec![
            Span::styled(format!("{label:>label_width$}  "), if focused { HEAD } else { DIM }),
            Span::raw(form.fields[i].clone()),
        ]);
        frame.render_widget(Paragraph::new(line), Rect::new(inner.x, inner.y + i as u16, inner.width, 1));
        if focused {
            frame.set_cursor_position((
                inner.x + label_width as u16 + 2 + form.fields[i].chars().count() as u16,
                inner.y + i as u16,
            ));
        }
    }
    let below = form.labels.len() as u16 + 1;
    if inner.height > below {
        // The send form says whose account the recipient's is, once known.
        let named = (form.command == "send")
            .then(|| w.names.get(form.fields[0].trim()).filter(|name| !name.is_empty()))
            .flatten()
            .map(|name| format!("To {}: {name}", form.fields[0].trim()));
        let note = Paragraph::new(named.unwrap_or_else(|| form.note.to_string())).style(DIM);
        frame.render_widget(note, Rect::new(inner.x, inner.y + below, inner.width, 1));
    }
}

fn confirm(frame: &mut Frame, area: Rect, title: &str, text: &[String]) {
    let inner = popup(frame, area, 70, text.len() as u16 + 4, title);
    let mut lines: Vec<Line> = text.iter().map(|t| Line::from(format!("  {t}"))).collect();
    lines.push(Line::from(""));
    lines.push(Line::styled("  Enter: buy    Esc: no", HEAD));
    frame.render_widget(Paragraph::new(lines), inner);
}

fn token(frame: &mut Frame, area: Rect, w: &Wallet, token: &api::TokenInfo) {
    let held: Vec<&api::Held> = w.held.rows.iter().filter(|h| h.token_id == token.id).collect();
    let inner = popup(frame, area, 64, 13 + held.len().min(4) as u16 + if held.is_empty() { 0 } else { 1 }, &format!(" Token {} ", token.label()));
    let balance = w.balances.rows.iter().find(|b| b.token.id == token.id);
    let mut lines = vec![
        Line::from(format!("  number        #{}", token.id)),
        Line::from(format!("  symbol        {}", if token.symbol.is_empty() { "(none)" } else { &token.symbol })),
        Line::from(format!("  decimals      {}", token.precision)),
        Line::from(format!("  issued        {}", token.issued)),
        Line::from(format!("  burned        {}", token.burned)),
        Line::from(format!("  at most       {}", token.max_issued)),
        Line::from(format!("  recallable    {}", if token.unrecallable { "no" } else { "yes, by its issuer" })),
        Line::from(format!("  icon          {}", if token.icon_hash.is_empty() { "(none)" } else { "yes" })),
    ];
    if let Some(balance) = balance {
        lines.push(Line::from(""));
        lines.push(Line::from(format!("  you can spend {}", balance.amount)));
        lines.push(Line::from(format!("  deposits      {}", state_words(&balance.state))));
    }
    if !held.is_empty() {
        lines.push(Line::styled("  held for you:", DIM));
        for h in held.iter().take(4) {
            lines.push(Line::from(format!(
                "    {} by {} (type {}){}",
                h.amount,
                h.custodian,
                h.kind,
                if h.withdrawable { "  w withdraws" } else { "" }
            )));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

pub fn wallet(frame: &mut Frame, w: &Wallet) {
    let area = frame.area();
    if area.height < 4 || area.width < 30 {
        frame.render_widget(Paragraph::new("too small"), area);
        return;
    }
    // A request of another app's to decide: the whole screen is this,
    // explained by the wallet, which is the one that knows what is asked.
    if let Mode::Asking(asking) = &w.mode {
        return self::asking(frame, area, asking, w);
    }
    let [tabs, status, body, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);

    // The tabs: each can be pointed at, and stands for its number's key.
    let mut spans = Vec::new();
    let mut at = tabs.x;
    for (number, tab) in TABS.into_iter().enumerate() {
        let width = tab_title(w, tab).chars().count() as u16;
        psibase_client_plugin::term::hit(Rect::new(at, tabs.y, width.min(tabs.width.saturating_sub(at - tabs.x)), 1), (number + 1).to_string());
        at += width + 1;
    }
    for tab in TABS {
        let style = if tab == w.tab {
            Style::new().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Gray)
        };
        spans.push(Span::styled(tab_title(w, tab), style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), tabs);

    // Whether what is shown is current.
    let line = match &w.summary {
        None => Line::styled("  reading your wallet from the network…", DIM),
        Some(s) => {
            let who = if s.user.is_empty() { "not signed in: only what is public".to_string() } else { s.user.clone() };
            let state = match s.status.as_str() {
                sync::LIVE => Span::styled(format!("current as of block {}", s.block), Style::new().fg(Color::Green)),
                sync::ANSWERED => Span::styled(
                    format!("as of block {}, a snapshot, not live: {}", s.block, s.reason),
                    Style::new().fg(Color::Yellow),
                ),
                sync::FAILED => Span::styled(
                    format!("cannot be read now: {} (asked again shortly)", s.reason),
                    Style::new().fg(Color::LightRed),
                ),
                sync::STALE => Span::styled(
                    format!("as of block {}, NOT current: {}", s.block, s.reason),
                    Style::new().fg(Color::LightRed),
                ),
                _ => Span::styled("starting", DIM),
            };
            Line::from(vec![Span::styled(format!("  {who}  ·  "), DIM), state])
        }
    };
    frame.render_widget(Paragraph::new(line), status);

    match w.tab {
        Tab::Balances => balances(frame, body, w),
        Tab::Waiting => waiting(frame, body, w),
        Tab::Activity => activity(frame, body, w),
        Tab::Requests => requests(frame, body, w),
        Tab::Issuer => owned(frame, body, w),
        Tab::Permissions => permissions(frame, body, w),
        Tab::Subs => subs(frame, body, w),
    }

    // The foot: the command line, or what the last command came to.
    let below = match w.tab {
        Tab::Balances => more(&w.balances),
        Tab::Waiting => more(&w.waiting),
        Tab::Activity => more(&w.activity),
        Tab::Requests => more(&w.requests),
        Tab::Issuer => more(&w.owned),
        Tab::Permissions => more(&w.permissions),
        Tab::Subs => more(&w.subs),
    };
    match &w.mode {
        Mode::Command(text) => {
            frame.render_widget(Paragraph::new(format!(":{text}")), foot);
            frame.set_cursor_position((foot.x + 1 + text.chars().count() as u16, foot.y));
        }
        _ => {
            let style = if w.failed {
                Style::new().fg(Color::LightRed)
            } else if w.busy {
                Style::new().fg(Color::Yellow)
            } else {
                Style::new().fg(Color::Green)
            };
            let mut spans = vec![Span::styled(format!(" {}", w.message), style)];
            if !below.is_empty() {
                spans.push(Span::styled(format!("   {below}"), DIM));
            }
            frame.render_widget(Paragraph::new(Line::from(spans)), foot);
        }
    }

    match &w.mode {
        Mode::Form(f) => form(frame, body, f, w),
        Mode::Token(t) => token(frame, body, w, t),
        Mode::Confirm { title, text, .. } => confirm(frame, body, title, text),
        _ => {}
    }
}
