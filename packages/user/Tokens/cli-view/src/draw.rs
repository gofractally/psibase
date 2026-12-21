//! Drawing: the wallet's state as a frame. Nothing here changes anything.

use crate::{Mode, Tab, Wallet, TABS};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;
use tokens_client_api as api;

const DIM: Style = Style::new().fg(Color::DarkGray);
const HEAD: Style = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
const PICK: Style = Style::new().add_modifier(Modifier::REVERSED);

/// How an ACCOUNT NAME is shown, everywhere in this view: `@name`, whole
/// and exact, in a colour and weight nothing else here has. Only for a
/// name the program knows to be an account's (a stamp, an address, the
/// signed-in user): NEVER for text a person or another app wrote (a memo
/// is shown as it is and is not searched for names).
pub const NAME: Style = Style::new()
    .fg(Color::LightMagenta)
    .add_modifier(Modifier::BOLD);

pub fn name(account: &str) -> Span<'static> {
    Span::styled(format!("@{account}"), NAME)
}

/// A tag in an address's words, as the plugin wrote the address (the
/// rule is the API's, `api::tag_name`, and the plugin applies it: `name`
/// is written only for a sub-account of the user's own): nothing for no
/// tag, that name in quotes, else the tag's number in decimal digits.
/// The view never reads a number as a name itself.
fn tag_words(address: &api::Address) -> String {
    match (address.tag, address.name.as_str()) {
        (0, _) => String::new(),
        (tag, "") => format!(" tag {tag}"),
        (_, name) => format!(" \"{name}\""),
    }
}

/// A token's icon as its facts say it: the content id's text of its
/// handle (`b`, then the 36 bytes in base32, lower case, no padding: what
/// the image's address ends with, on any host), or "none". Bytes
/// that are no handle (not 36) are said to be none too: there is no image
/// to name.
pub fn icon_text(handle: &[u8]) -> String {
    if handle.len() != 36 {
        return "none".to_string();
    }
    const LETTERS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut text = String::from("b");
    let (mut bits, mut held) = (0u32, 0u32);
    for byte in handle {
        bits = (bits << 8) | u32::from(*byte);
        held += 8;
        while held >= 5 {
            held -= 5;
            text.push(LETTERS[((bits >> held) & 31) as usize] as char);
        }
    }
    if held > 0 {
        text.push(LETTERS[((bits << (5 - held)) & 31) as usize] as char);
    }
    text
}

/// A tokens address in words, its accounts as names: "@bob", or "what
/// @exchange holds for @alice (type 16)".
fn place(address: &api::Address) -> Vec<Span<'static>> {
    let tag = tag_words(address);
    if address.is_own() {
        vec![name(&address.trustee)]
    } else if api::same_account(&address.trustee, &address.beneficiary) {
        vec![
            name(&address.trustee),
            Span::raw(format!("'s own holding of type {}{tag}", address.kind)),
        ]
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
        Tab::Waiting => match summary.map_or((0, false), |s| {
            (s.waiting_for_me + s.waiting_from_me, s.more_waiting)
        }) {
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

/// The row of the screen a list's first row is on: the tabs, the status
/// line, the banner's line and the table's heading are above it.
pub const FIRST_ROW: u16 = 4;

/// A sentence of the plugin's, with the accounts it lists marked: `@name`
/// is styled where `name` is one of `names`, and nowhere else (a memo is
/// never passed here). Where Profiles gave the account a display name, it
/// follows in brackets.
pub fn said(text: &str, names: &[String], w: &Wallet) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = text;
    'text: while !rest.is_empty() {
        // The next `@name` that is a whole name of the list.
        let mut from = 0;
        while let Some(at) = rest[from..].find('@').map(|i| i + from) {
            let after = &rest[at + 1..];
            let found = names
                .iter()
                .filter(|n| after.starts_with(n.as_str()))
                .max_by_key(|n| n.len())
                .filter(|n| {
                    !after[n.len()..]
                        .starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
                });
            if let Some(found) = found {
                if at > 0 {
                    spans.push(Span::raw(rest[..at].to_string()));
                }
                spans.push(name(found));
                if let Some(display) = w.names.get(found.as_str()).filter(|d| !d.is_empty()) {
                    spans.push(Span::styled(format!(" ({display})"), DIM));
                }
                rest = &after[found.len()..];
                continue 'text;
            }
            from = at + 1;
        }
        spans.push(Span::raw(rest.to_string()));
        break;
    }
    spans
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

/// A list of `len` rows, `selected` of them picked; `empty` where none.
fn listed(
    frame: &mut Frame,
    area: Rect,
    loaded: bool,
    len: usize,
    selected: usize,
    empty: &str,
    table: Table,
) {
    if !loaded {
        frame.render_widget(Paragraph::new("  …").style(DIM), area);
        return;
    }
    if len == 0 {
        frame.render_widget(
            Paragraph::new(format!("\n  {empty}"))
                .style(DIM)
                .wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    // Each row can be pointed at: `row:N` (the view's own word, which its
    // key handler takes as a press on that row).
    for row in 0..(len as u16).min(area.height.saturating_sub(1)) {
        psibase_client_plugin::term::hit(
            Rect::new(area.x, area.y + 1 + row, area.width, 1),
            format!("row:{row}"),
        );
    }
    let mut state = TableState::default().with_selected(Some(selected));
    frame.render_stateful_widget(table, area, &mut state);
}

fn list<T>(frame: &mut Frame, area: Rect, list: &crate::List<T>, empty: &str, table: Table) {
    listed(
        frame,
        area,
        list.loaded,
        list.rows.len(),
        list.selected,
        empty,
        table,
    )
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

/// The width of a column of tokens' labels: the longest shown, whole
/// (`issuer.name` is at most 10 + 1 + 18 characters), and never under
/// `least`.
fn label_width<'a>(labels: impl Iterator<Item = &'a str>, least: u16) -> u16 {
    labels
        .map(|label| label.chars().count() as u16)
        .max()
        .unwrap_or(0)
        .clamp(least, 29)
}

/// The user's tokens: each with the three figures of its three groups
/// (yours, held for you, held by you) under the plugin's own labels, and
/// what waits to be claimed of one not accepted yet. Enter opens a token.
fn balances(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .tokens
        .rows
        .iter()
        .map(|token| {
            let mut cells = vec![Cell::from(token.token_name.clone())
                .style(Style::new().add_modifier(Modifier::BOLD))];
            for figure in &token.figures {
                cells.push(right(&figure.figure).style(if figure.zero {
                    DIM
                } else {
                    Style::new()
                }));
            }
            let mut last = said(&token.to_claim, &token.names, w);
            if !token.status.is_empty() {
                last.push(Span::styled(
                    token.status.clone(),
                    Style::new().fg(Color::LightRed),
                ));
            }
            cells.push(Cell::from(Line::from(last)));
            Row::new(cells)
        })
        .collect();
    // The headings of the three figures are the plugin's labels.
    let labels: Vec<String> = match w.tokens.rows.first() {
        Some(token) => token
            .figures
            .iter()
            .map(|f| format!("{:>16}", f.label))
            .collect(),
        None => Vec::new(),
    };
    let mut header = vec!["Token"];
    header.extend(labels.iter().map(String::as_str));
    header.push("");
    let token = label_width(w.tokens.rows.iter().map(|t| t.token_name.as_str()), 12);
    let mut widths = vec![Constraint::Length(token)];
    widths.extend(labels.iter().map(|_| Constraint::Length(16)));
    widths.push(Constraint::Fill(1));
    let empty = w.home.as_ref().map(|h| h.empty.clone()).unwrap_or_default();
    list(
        frame,
        area,
        &w.tokens,
        &empty,
        table(&header, rows, &widths),
    );
}

fn subs(frame: &mut Frame, area: Rect, w: &Wallet) {
    let subs = w.subs();
    let rows = subs
        .iter()
        .map(|row| {
            Row::new(vec![
                Cell::from(row.shown.what.clone()),
                Cell::from(row.token_name.clone()),
                right(&row.shown.amount),
                Cell::from(row.shown.detail.clone()),
            ])
        })
        .collect();
    let token = label_width(subs.iter().map(|row| row.token_name.as_str()), 10);
    let widths = [
        Constraint::Fill(3),
        Constraint::Length(token),
        Constraint::Length(24),
        Constraint::Fill(2),
    ];
    let header = ["SUB-ACCOUNT", "TOKEN", "                  AMOUNT", ""];
    // (What is in a sub-account is yours and is NOT in the figure of your
    // balance: it is listed beside it, once.)
    listed(
        frame,
        area,
        w.accounts.loaded,
        subs.len(),
        w.sub_selected.min(subs.len().saturating_sub(1)),
        "You have no sub-account. n sets an amount apart under a name: it is still yours, out of what you can spend by mistake.",
        table(&header, rows, &widths),
    );
}

fn waiting(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .waiting
        .rows
        .iter()
        .map(|t| {
            let shown = &t.shown;
            let note = if shown.status.is_empty() {
                &shown.detail
            } else {
                &shown.status
            };
            Row::new(vec![
                Cell::from(Line::from(said(&shown.what, &shown.names, w))),
                right(&shown.amount),
                // As it was written: not a place where a name is marked.
                Cell::from(t.transfer.memo.clone()),
                Cell::from(Line::from(said(note, &shown.names, w))),
            ])
        })
        .collect();
    let widths = [
        Constraint::Fill(3),
        Constraint::Length(24),
        Constraint::Fill(3),
        Constraint::Fill(4),
    ];
    let header = ["WAITS", "                  AMOUNT", "MEMO", ""];
    list(
        frame,
        area,
        &w.waiting,
        "Nothing waits: no transfer to accept, none of yours unaccepted.",
        table(&header, rows, &widths),
    );
}

fn activity(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .activity
        .rows
        .iter()
        .map(|a| {
            let colour = match a.effect.as_str() {
                "in" => Color::Green,
                "out" => Color::Red,
                _ => Color::Gray,
            };
            Row::new(vec![
                Cell::from(format!("{} {}", a.day, a.clock)),
                Cell::from(Line::from(said(&a.title, &a.names, w))),
                // Of every token: the figure with its sign, and the token's name.
                Cell::from(Line::from(format!("{} {}", a.figure, a.token_name)).right_aligned())
                    .style(Style::new().fg(colour)),
                // As it was written: not a place where a name is marked.
                // A transfer that waited has two: what its sender said,
                // then what was said on ending it.
                Cell::from(match (a.sent_memo.is_empty(), a.memo.is_empty()) {
                    (true, _) => a.memo.clone(),
                    (false, true) => a.sent_memo.clone(),
                    (false, false) => format!("{} / {}", a.sent_memo, a.memo),
                }),
            ])
        })
        .collect();
    let widths = [
        Constraint::Length(19),
        Constraint::Fill(5),
        Constraint::Length(24),
        Constraint::Fill(3),
    ];
    let header = ["WHEN", "WHAT", "                  AMOUNT", "MEMO"];
    list(
        frame,
        area,
        &w.activity,
        "Nothing has happened yet.",
        table(&header, rows, &widths),
    );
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
            } else if r.kind == "unknown-outcome" && !r.error.contains(api::NOT_KNOWN) {
                format!(
                    "no word came back; it may still have happened ({})",
                    r.error
                )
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
    let widths = [
        Constraint::Length(4),
        Constraint::Length(10),
        Constraint::Length(34),
        Constraint::Min(8),
    ];
    let header = ["#", "STATUS", "WHAT YOU ASKED", "TRANSACTION, OR WHY NOT"];
    list(
        frame,
        area,
        &w.requests,
        "You have asked for nothing in this session.",
        table(&header, rows, &widths),
    );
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
    let block = Block::default()
        .borders(Borders::ALL)
        .title(title.to_string())
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    inner
}

fn owned(frame: &mut Frame, area: Rect, w: &Wallet) {
    let rows = w
        .owned
        .rows
        .iter()
        .map(|t| {
            Row::new(vec![
                Cell::from(t.label.clone()).style(Style::new().add_modifier(Modifier::BOLD)),
                Cell::from(format!("#{}", t.id)),
                right(&t.issued),
                right(&t.max_issued),
                Cell::from(if t.unrecallable { "no" } else { "yes" }),
                Cell::from(if t.icon.is_empty() { "—" } else { "yes" }),
                Cell::from(if t.cancelled != 0 {
                    "cancelled, to be removed"
                } else if t.open_to_all {
                    "anyone, for good"
                } else if t.approves_holders {
                    "those you approve"
                } else {
                    "anyone"
                }),
            ])
        })
        .collect();
    // (A token's label, whole and as given: "mybank.usd-savings".)
    let widths = [
        Constraint::Length(label_width(
            w.owned.rows.iter().map(|t| t.label.as_str()),
            20,
        )),
        Constraint::Length(6),
        Constraint::Length(18),
        Constraint::Length(18),
        Constraint::Length(10),
        Constraint::Length(5),
        Constraint::Min(8),
    ];
    let header = [
        "TOKEN",
        "NUMBER",
        "            ISSUED",
        "           AT MOST",
        "RECALLABLE",
        "ICON",
        "HOLDERS",
    ];
    list(
        frame,
        area,
        &w.owned,
        "You issue no token. n makes one.",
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
        Constraint::Length(label_width(
            w.permissions.rows.iter().map(|p| p.token.as_str()),
            8,
        )),
        Constraint::Length(14),
        Constraint::Length(14),
        Constraint::Length(9),
        Constraint::Length(14),
        Constraint::Min(8),
    ];
    let header = [
        "APP",
        "TOKEN",
        "  EACH PAYMENT",
        "      IN TOTAL",
        "IN ANY",
        "         TAKEN",
        "LEFT FOR NOW",
    ];
    // What waits for a decision, below the list.
    let area = if w.asked.is_empty() {
        area
    } else {
        let height = (w.asked.len() as u16 + 1).min(area.height / 2);
        let [above, below] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(height)]).areas(area);
        let mut lines = vec![Line::styled("Waiting for your decision", HEAD)];
        for ask in &w.asked {
            lines.push(match ask.what.as_str() {
                api::what::BALANCES => says![
                    "  ",
                    name(&ask.app),
                    " asks to see your balances   (r: decide)"
                ],
                api::what::PAYMENT => {
                    says![
                        "  ",
                        name(&ask.origin),
                        // (A list of payments: its first line, and how many follow.)
                        format!(
                            " asks to move {} {}{}   (r: decide)",
                            ask.amount.clone().unwrap_or_default(),
                            ask.token,
                            match ask.more {
                                Some(more) if more > 0 => format!(" and {more} more"),
                                _ => String::new(),
                            }
                        )
                    ]
                }
                _ => says![
                    "  ",
                    name(&ask.app),
                    format!(" asks to take payments in {}   (r: decide)", ask.token)
                ],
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
    let (asker, app, token) = (
        ask.asker.as_str(),
        ask.sender.as_str(),
        approval.token.as_str(),
    );
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let key = |text: String| Span::styled(text, bold);
    // The name, in a box of its own, reversed: nothing else on the screen
    // is as large.
    let width = (asker.chars().count() as u16 + 12).min(area.width);
    let [banner, rest] = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(area);
    let boxed = Rect::new(
        banner.x + 1.min(banner.width.saturating_sub(width)),
        banner.y,
        width,
        3,
    );
    let block = Block::default().borders(Borders::ALL).border_style(NAME);
    let inner = block.inner(boxed);
    frame.render_widget(block, boxed);
    frame.render_widget(
        Paragraph::new(format!("@{asker}"))
            .style(NAME.add_modifier(Modifier::REVERSED))
            .centered(),
        inner,
    );

    let mut lines = Vec::new();
    let first = match ask.first_approved {
        Some(at) if !ask.first_time => Line::from(vec![
            Span::styled("  You first approved ", DIM),
            name(asker),
            Span::styled(format!(" here on {}.", crate::day(at)), DIM),
        ]),
        _ => says![
            "  You have not approved anything for ",
            name(asker),
            " on this device before."
        ],
    };
    let via = (app != asker).then(|| {
        says![
            "  The request was sent by the plugin of ",
            name(app),
            ", while you were in the app ",
            name(asker),
            "."
        ]
    });
    match ask.what.as_str() {
        api::what::PAYMENT => {
            let me = ask.user.as_str();
            let several = ask.payments.len() > 1;
            lines.push(Line::from(vec![
                name(asker),
                Span::styled(" asks the wallet to move your tokens", HEAD),
            ]));
            // EVERY LINE of the request, in the order it will happen: one
            // decision is for all of them.
            for (n, pay) in ask.payments.iter().enumerate() {
                let token = approval.tokens.get(n).map_or("", String::as_str);
                lines.push(Line::from(""));
                if several {
                    lines.push(Line::styled(
                        format!("  Payment {} of {}", n + 1, ask.payments.len()),
                        HEAD,
                    ));
                }
                lines.push(says!["  Pay     ", key(format!("{} {token}", pay.amount))]);
                let mut from = vec![Span::raw("  From    ")];
                if pay.from.is_own() && api::same_account(&pay.from.trustee, &me) {
                    from.extend([Span::raw("your balance ("), name(me), Span::raw(")")]);
                } else {
                    from.extend(place(&pay.from));
                }
                lines.push(Line::from(from));
                let mut to = vec![Span::raw("  To      ")];
                to.extend(place(&pay.to));
                lines.push(Line::from(to));
                if !pay.memo.is_empty() {
                    // As it was written: not a place where a name is marked.
                    lines.push(Line::from(format!("  Memo    {}", pay.memo)));
                }
                if pay.accepts {
                    lines.push(Line::styled(
                        format!("  You have not accepted {token}: approving also accepts it (you agree to its issuer's terms)."),
                        Style::new().fg(Color::Yellow),
                    ));
                }
                if pay.short {
                    lines.push(Line::styled(
                        "  You do not have enough for this payment.",
                        Style::new().fg(Color::LightRed),
                    ));
                }
            }
            if several {
                lines.push(Line::from(""));
                lines.push(says![
                    "  They are steps of one transaction ",
                    name(asker),
                    " is building: all of it happens, or none."
                ]);
            } else {
                lines.push(says![
                    "  It is one step of a transaction ",
                    name(asker),
                    " is building: all of it happens, or none."
                ]);
            }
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
                    Span::styled(
                        "  Read the name before you approve: ",
                        Style::new().fg(Color::Yellow),
                    ),
                    name(asker),
                    Span::styled(
                        ". Anyone can make an account with a name close to one you know.",
                        Style::new().fg(Color::Yellow),
                    ),
                ]));
            }
            lines.push(Line::from(""));
            // (One line: its amount, in its token; the same token the
            // limits of "and in future" are in.)
            let amount = ask.payments.first().map_or("", |pay| pay.amount.as_str());
            match &approval.limits {
                None if ask.payments.iter().any(|pay| pay.short) => {
                    lines.push(Line::from(
                        "  It cannot be approved: you do not have enough for it. You can decline it.",
                    ));
                }
                None if several => {
                    lines.push(says![
                        key(format!(
                            "  a   Approve all {} payments for ",
                            ask.payments.len()
                        )),
                        name(asker)
                    ]);
                }
                None => {
                    lines.push(says![
                        key(format!("  a   Approve {amount} {token} for ")),
                        name(asker)
                    ]);
                    lines.push(says![
                        key("  f   Approve, and let ".to_string()),
                        name(asker),
                        key(" do the like in future (you set the limits)".to_string())
                    ]);
                }
                Some(form) => {
                    lines.push(Line::from(vec![
                        Span::styled("  What ", HEAD),
                        name(asker),
                        Span::styled(" may pay there without asking, from now on:", HEAD),
                    ]));
                    let labels = [
                        format!("At most, a payment ({token})"),
                        format!("At most, in all ({token})"),
                        "In any (days)".to_string(),
                    ];
                    for (i, label) in labels.iter().enumerate() {
                        let cursor = if i == form.focus { "▏" } else { "" };
                        let style = if i == form.focus { bold } else { Style::new() };
                        lines.push(Line::styled(
                            format!(
                                "  {} {label:<28} {}{cursor}",
                                if i == form.focus { "›" } else { " " },
                                form.fields[i]
                            ),
                            style,
                        ));
                    }
                    lines.push(Line::from("  The wallet counts what is paid and refuses what is over. You take it back in Permissions."));
                    lines.push(says![
                        key(format!(
                            "  Enter   Approve {amount} {token} and these limits for "
                        )),
                        name(asker)
                    ]);
                }
            }
        }
        api::what::BALANCES => {
            lines.push(Line::from(vec![
                name(app),
                Span::styled(" asks to see your balances", HEAD),
            ]));
            lines.push(Line::from(""));
            lines.push(says![
                "  The app ",
                name(app),
                " wants to read, on this device: your balances;"
            ]);
            lines.push(Line::from("  which tokens you have accepted or rejected."));
            lines.push(Line::from(
                "  It can read them whenever you use it; it cannot move anything.",
            ));
            lines.push(says![
                "  It asked while you were in the app ",
                name(asker),
                "."
            ]);
            lines.push(Line::from(""));
            lines.push(Line::from(
                "  The wallet remembers your answer on this device, either way:",
            ));
            lines.push(says![
                "  ",
                name(app),
                " is not asked about again until you have the wallet forget it."
            ]);
            lines.push(Line::from(""));
            lines.push(says![
                key("  a   Let ".to_string()),
                name(app),
                key(" see your balances".to_string())
            ]);
        }
        api::what::PERMISSION => {
            let limits = ask.standing.clone().unwrap_or_default();
            lines.push(Line::from(vec![
                name(app),
                Span::styled(format!(" asks to take payments in {token}"), HEAD),
            ]));
            lines.push(Line::from(""));
            lines.push(says![
                "  The app ",
                name(app),
                format!(" asks to take {token} from your balance without asking each time:")
            ]);
            lines.push(Line::from(format!(
                "    at most {} {token} a payment",
                limits.each
            )));
            lines.push(Line::from(format!(
                "    at most {} {token} in any {} days",
                limits.total, limits.days
            )));
            lines.push(says![
                "  Payments go to the account ",
                name(app),
                " only. It asked while you were in the app ",
                name(asker),
                "."
            ]);
            lines.push(Line::from(""));
            lines.push(Line::from(
                "  The wallet counts what it takes and refuses what is over these limits.",
            ));
            lines.push(Line::from(
                "  You can take this back here, in the wallet (Permissions), at any time.",
            ));
            lines.push(Line::from(""));
            lines.push(says![
                key("  a   Allow ".to_string()),
                name(app),
                key(" these payments".to_string())
            ]);
        }
        // A kind this wallet does not know: never shown as a payment.
        _ => {
            lines.push(Line::from(vec![
                name(asker),
                Span::styled(" asks for something this wallet cannot show", HEAD),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(
                "  It cannot be approved here. Update the wallet, or decline.",
            ));
            lines.extend(via);
            lines.push(Line::from(""));
        }
    }
    if approval.limits.is_none() {
        lines.push(Line::styled("  d   Decline", bold));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(
        format!("  {}", w.message),
        Style::new().fg(if w.failed {
            Color::LightRed
        } else {
            Color::Green
        }),
    ));
    // (A line too long for the screen goes on below, between words: a
    // name, which has no space in it, is never cut or split.)
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), rest);
}

/// A form: the plugin's title, fields, problems, note and caution, laid
/// out over the whole body (its sentences are as long as they are).
fn form(frame: &mut Frame, area: Rect, ticket: &crate::Ticket, w: &Wallet) {
    let f = &ticket.form;
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {} ", f.title))
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let warn = Style::new().fg(Color::Yellow);
    let bad = Style::new().fg(Color::LightRed);
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor = None;
    // What another app's link asks, said first.
    if let Some(asks) = f.asks.as_ref().filter(|asks| !asks.is_empty()) {
        lines.push(Line::from(said(asks, &f.names, w)));
        lines.push(Line::from(""));
    }
    if !f.problem.is_empty() {
        lines.push(Line::from(said(&f.problem, &f.names, w)).style(bad));
    }
    let label_width = f
        .fields
        .iter()
        .map(|l| l.label.chars().count())
        .max()
        .unwrap_or(6)
        .max(6);
    for (i, field) in f.fields.iter().enumerate() {
        // What a link asked for is shown as it is asked, and is not a
        // place the cursor goes.
        let asked = crate::fixed(field);
        let focused = i == ticket.focus && !asked;
        let typed = if asked {
            field.value.as_str()
        } else {
            ticket.draft.get(&field.name)
        };
        let mut spans = vec![Span::styled(
            format!("{:>label_width$}  ", field.label),
            if focused { HEAD } else { DIM },
        )];
        if asked {
            spans.push(Span::styled(
                typed.to_string(),
                Style::new().add_modifier(Modifier::BOLD),
            ));
        } else if typed.is_empty() && !focused && !field.placeholder.is_empty() {
            spans.push(Span::styled(field.placeholder.clone(), DIM));
        } else {
            spans.push(Span::raw(typed.to_string()));
        }
        if !field.unit.is_empty() {
            spans.push(Span::styled(format!(" {}", field.unit), DIM));
        }
        if focused {
            cursor = Some((
                inner.x + label_width as u16 + 2 + typed.chars().count() as u16,
                lines.len() as u16,
            ));
        }
        lines.push(Line::from(spans));
        // What the plugin says is wrong with it, as of when it was asked
        // (of what the field held then).
        if !field.problem.is_empty() && field.value == typed {
            lines.push(Line::styled(
                format!("{:>label_width$}  {}", "", field.problem),
                bad,
            ));
        }
    }
    // The send form says whose account the recipient's is, once known.
    if f.kind == api::draft::SEND {
        let to = ticket.draft.account.trim();
        if let Some(display) = w.names.get(to).filter(|d| !d.is_empty()) {
            lines.push(Line::styled(format!("To {to}: {display}"), DIM));
        }
    }
    lines.push(Line::from(""));
    if !f.note.is_empty() {
        lines.push(Line::from(said(&f.note, &f.names, w)).style(DIM));
    }
    if !f.caution.is_empty() {
        lines.push(Line::from(said(&f.caution, &f.names, w)).style(warn));
    }
    for offer in &f.offers {
        lines.push(Line::styled(offer.label.clone(), DIM));
    }
    if f.problem.is_empty() {
        lines.push(Line::from(""));
        let mut keys = vec![
            Span::styled("Enter  ", DIM),
            Span::styled(f.action.clone(), HEAD),
        ];
        // A request is done or not done: the plugin's word for "not".
        if let Some(decline) = f.decline.as_ref().filter(|d| !d.is_empty()) {
            keys.push(Span::styled("    Esc  ", DIM));
            keys.push(Span::styled(decline.clone(), HEAD));
        }
        lines.push(Line::from(keys));
    }
    if !w.message.is_empty() {
        let style = if w.failed {
            bad
        } else {
            Style::new().fg(Color::Green)
        };
        lines.push(Line::from(
            said(&w.message, &w.message_names, w)
                .into_iter()
                .map(|span| {
                    if span.style == NAME {
                        span
                    } else {
                        span.style(style)
                    }
                })
                .collect::<Vec<_>>(),
        ));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    if let Some((x, y)) = cursor {
        if y < inner.height {
            frame.set_cursor_position((x, inner.y + y));
        }
    }
}

/// A token's facts, over its balances (i): its record's members, under
/// the view's own labels.
fn facts(frame: &mut Frame, area: Rect, w: &Wallet, token: &api::TokenInfo) {
    let name = w
        .groups
        .as_ref()
        .map_or_else(|| token.label.clone(), |g| g.token_name.clone());
    let title = format!(" {name} ");
    let inner = popup(frame, area, 110, 12, &title);
    let lines = vec![
        // (What the token is called, as the plugin gives it.)
        Line::from(format!(
            "  name          {}   (token #{})",
            if token.label.is_empty() {
                "—"
            } else {
                &token.label
            },
            token.id
        )),
        Line::from(format!("  decimals      {}", token.precision)),
        Line::from(format!("  issued        {}", token.issued)),
        Line::from(format!("  retired       {}", token.retired)),
        Line::from(format!("  at most       {}", token.max_issued)),
        Line::from(format!(
            "  recallable    {}",
            if token.unrecallable {
                "no"
            } else {
                "yes, by its issuer"
            }
        )),
        Line::from(format!(
            "  cancellable   {}",
            if token.cancelled != 0 {
                "cancelled, to be removed"
            } else if token.uncancellable {
                "no"
            } else {
                "yes, by its issuer; balances are then gone"
            }
        )),
        Line::from(if token.may_proxy == 0 {
            "  run by        the network's own rules, for good".to_string()
        } else {
            format!(
                "  run by        its issuer's contract ({}; may come to: {})",
                tokens_client_api::proxy::words(token.proxies),
                tokens_client_api::proxy::words(token.may_proxy)
            )
        }),
        Line::from(format!("  icon          {}", icon_text(&token.icon))),
    ];
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// The widths of a group's columns: the other account, the name, the amount.
const PARTY: usize = 15;
const NAME_COLUMN: usize = 32;
const AMOUNT: usize = 16;

fn padded(text: &str, width: usize) -> String {
    format!("{text:<width$}")
}

/// ONE TOKEN'S BALANCES IN THREE GROUPS, as the plugin answers them: the
/// user's own, what is held for the user, what the user holds for others.
/// Each group is a table (the other account, the name, the amount, then
/// what the row's terms let the user do, or who may move it); an empty
/// group is the plugin's one line. The row the selection is on shows the
/// rest of what the plugin says of it under it; its actions and their
/// keys are on the line below the body.
fn token(frame: &mut Frame, area: Rect, w: &Wallet) {
    frame.render_widget(Clear, area);
    let Some(g) = &w.groups else {
        frame.render_widget(Paragraph::new("  …").style(DIM), area);
        return;
    };
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let width = (area.width as usize).min(2 + PARTY + NAME_COLUMN + AMOUNT);
    let selected = w
        .token_rows()
        .get(w.group_selected)
        .map(|row| row.key.clone());
    let mut picked_line = 0;
    let mut lines: Vec<Line> = vec![Line::styled(format!("  {}", g.title), bold)];
    if !g.to_claim.is_empty() {
        lines.push(
            Line::from(said(&format!("  {}", g.to_claim), &g.names, w))
                .style(Style::new().fg(Color::Yellow)),
        );
    }
    for note in &g.notes {
        lines.push(Line::from(said(&format!("  {note}"), &g.names, w)).style(DIM));
    }
    // What is said of a row beside its figure: who may move it, then
    // what its terms let the user do.
    let beside = |row: &api::GroupRow| -> Vec<Span<'static>> {
        let mut spans = Vec::new();
        if !row.note.is_empty() {
            spans.extend(said(&row.note, &row.names, w));
        }
        for action in &row.actions {
            if !spans.is_empty() {
                spans.push(Span::styled("  ·  ", DIM));
            }
            spans.push(Span::styled(
                action.label.clone(),
                if action.primary { bold } else { Style::new() },
            ));
        }
        spans
    };
    // Under a row: its sentences always (fuel says what is credit and
    // what waits); under the row the selection is on, also its memo as
    // written and its terms as marks.
    let under = |row: &api::GroupRow, picked: bool, lines: &mut Vec<Line>| {
        let indent = " ".repeat(6);
        for sentence in &row.detail {
            lines.push(Line::from(said(&format!("{indent}{sentence}"), &row.names, w)).style(DIM));
        }
        if picked {
            if !row.memo.is_empty() {
                // As it was written: not a place where a name is marked.
                lines.push(Line::from(format!("{indent}“{}”", row.memo)));
            }
            if !row.marks.is_empty() {
                let mut spans = vec![Span::raw(indent.clone())];
                for (i, mark) in row.marks.iter().enumerate() {
                    if i > 0 {
                        spans.push(Span::styled("  ·  ", DIM));
                    }
                    let style = match mark.tone.as_str() {
                        "frozen" => Style::new().fg(Color::LightRed),
                        "order" => Style::new().fg(Color::Cyan),
                        _ => DIM,
                    };
                    spans.extend(said(&mark.text, &row.names, w).into_iter().map(|span| {
                        if span.style == NAME {
                            span
                        } else {
                            span.style(style)
                        }
                    }));
                }
                lines.push(Line::from(spans));
            }
        }
    };
    for group in [&g.yours, &g.held_for_you, &g.held_by_you] {
        // The group's heading, with what it adds up to at the amounts' column.
        let total = if group.total_note.is_empty() {
            group.total.clone()
        } else {
            format!("{} {}", group.total, group.total_note)
        };
        let head = if group.role.is_empty() {
            group.heading.clone()
        } else {
            format!("{}  {}", group.heading, group.role)
        };
        // The user's own balance, where it has no rows of its own under
        // it, is this line: it can be stepped onto like a row.
        let own_line = group.id == api::group::YOURS && group.rows.is_empty();
        let picked = own_line && selected.as_deref() == Some(g.balance.key.as_str());
        if picked {
            picked_line = lines.len();
        }
        let pad = width
            .saturating_sub(2 + head.chars().count() + total.chars().count())
            .max(2);
        let mut spans = vec![
            Span::raw(if picked { "› " } else { "  " }),
            Span::styled(group.heading.clone(), HEAD),
            Span::styled(
                if group.role.is_empty() {
                    String::new()
                } else {
                    format!("  {}", group.role)
                },
                DIM,
            ),
            Span::raw(" ".repeat(pad)),
            Span::styled(total, bold),
        ];
        if own_line {
            let said_beside = beside(&g.balance);
            if !said_beside.is_empty() {
                spans.push(Span::raw("   "));
                spans.extend(said_beside);
            }
        }
        lines.push(Line::from(spans).style(if picked { PICK } else { Style::new() }));
        if own_line {
            under(&g.balance, picked, &mut lines);
        }
        if !group.empty.is_empty() {
            lines.push(Line::styled(format!("    {}", group.empty), DIM));
        }
        if !group.rows.is_empty() {
            lines.push(Line::styled(
                format!(
                    "    {}{}{:>AMOUNT$}",
                    padded(&group.party_heading, PARTY),
                    padded(&group.name_heading, NAME_COLUMN - 2),
                    group.amount_heading
                ),
                DIM,
            ));
        }
        for row in &group.rows {
            let picked = selected.as_deref() == Some(row.key.as_str());
            if picked {
                picked_line = lines.len();
            }
            let mut spans = vec![Span::raw(if picked { "  › " } else { "    " })];
            if row.party.is_empty() {
                spans.push(Span::raw(" ".repeat(PARTY)));
            } else {
                spans.push(name(&row.party));
                spans.push(Span::raw(
                    " ".repeat(PARTY.saturating_sub(row.party.chars().count() + 1)),
                ));
            }
            // (A name that begins with what somebody wrote is shown as it
            // is: not a place where an account is marked.)
            spans.push(Span::styled(padded(&row.name, NAME_COLUMN - 2), bold));
            spans.push(Span::raw(format!("{:>AMOUNT$}", row.figure)));
            let said_beside = beside(row);
            if !said_beside.is_empty() {
                spans.push(Span::raw("   "));
                spans.extend(said_beside);
            }
            lines.push(Line::from(spans).style(if picked { PICK } else { Style::new() }));
            under(row, picked, &mut lines);
        }
    }
    if !g.more.is_empty() {
        lines.push(Line::styled(format!("  {}", g.more), DIM));
    }
    // The row the selection is on stays in sight.
    let scroll = (picked_line as u16 + 3).saturating_sub(area.height);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
}

pub fn wallet(frame: &mut Frame, w: &Wallet) {
    let area = frame.area();
    if area.height < 6 || area.width < 30 {
        frame.render_widget(Paragraph::new("too small"), area);
        return;
    }
    // A request of another app's to decide: the whole screen is this,
    // explained by the wallet, which is the one that knows what is asked.
    if let Mode::Asking(asking) = &w.mode {
        return self::asking(frame, area, asking, w);
    }
    let [tabs, status, banner, body, about, actions, foot] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    // The tabs: each can be pointed at, and stands for its number's key.
    let mut spans = Vec::new();
    let mut at = tabs.x;
    for (number, tab) in TABS.into_iter().enumerate() {
        let width = tab_title(w, tab).chars().count() as u16;
        psibase_client_plugin::term::hit(
            Rect::new(
                at,
                tabs.y,
                width.min(tabs.width.saturating_sub(at - tabs.x)),
                1,
            ),
            (number + 1).to_string(),
        );
        at += width + 1;
    }
    for tab in TABS {
        let style = if tab == w.tab {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Gray)
        };
        spans.push(Span::styled(tab_title(w, tab), style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), tabs);

    // Who, how much of what, and whether what is shown is current: the
    // plugin's sentences, one after the other.
    match &w.home {
        None => frame.render_widget(Paragraph::new(Line::styled("  …", DIM)), status),
        Some(home) => {
            let live = &home.liveness;
            let colour = match live.state.as_str() {
                api::live::LIVE => Color::Green,
                api::live::SNAPSHOT | api::live::STARTING => Color::Yellow,
                _ => Color::LightRed,
            };
            let mut spans = vec![Span::raw("  ")];
            if !home.user.is_empty() {
                spans.push(name(&home.user));
                spans.push(Span::styled("  ·  ", DIM));
            }
            for part in [&home.title, &home.waiting] {
                if !part.is_empty() {
                    spans.push(Span::styled(format!("{part}  ·  "), DIM));
                }
            }
            // The whole line, by this view's choice: every view shows the
            // LABEL (`live.label`, which the line begins with); a terminal
            // has the room for when and as of which block too.
            spans.push(Span::styled(live.text.clone(), Style::new().fg(colour)));
            frame.render_widget(Paragraph::new(Line::from(spans)), status);
            // The newest transfer that waits; its memo as it was written.
            if !home.banner.is_empty() {
                let mut spans = vec![Span::raw("  ")];
                spans.extend(said(&home.banner, &home.names, w));
                if !home.banner_memo.is_empty() {
                    spans.push(Span::raw(format!("  ·  “{}”", home.banner_memo)));
                }
                spans.push(Span::styled(format!("  ·  {}", home.banner_hint), DIM));
                frame.render_widget(
                    Paragraph::new(Line::from(spans)).style(Style::new().fg(Color::Yellow)),
                    banner,
                );
            }
        }
    }

    match w.tab {
        Tab::Balances => balances(frame, body, w),
        Tab::Waiting => waiting(frame, body, w),
        Tab::Activity => activity(frame, body, w),
        Tab::Requests => requests(frame, body, w),
        Tab::Issuer => owned(frame, body, w),
        Tab::Permissions => permissions(frame, body, w),
        Tab::Subs => subs(frame, body, w),
    }

    // The row the selection is on, in full: a table's column cuts a
    // sentence, this line has the screen's width.
    let subs = w.subs();
    let selected = match (&w.mode, w.tab) {
        (Mode::Normal, Tab::Waiting) => w.waiting.current().map(|r| &r.shown),
        (Mode::Normal, Tab::Subs) => subs
            .get(w.sub_selected.min(subs.len().saturating_sub(1)))
            .map(|r| &r.shown),
        _ => None,
    };
    if let Some(shown) = selected {
        let mut spans = vec![Span::raw("  ")];
        for part in [&shown.detail, &shown.status] {
            if !part.is_empty() {
                if spans.len() > 1 {
                    spans.push(Span::styled("  ·  ", DIM));
                }
                spans.extend(said(part, &shown.names, w));
            }
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), about);
    } else if let (Mode::Normal, Tab::Balances, Some(token)) = (&w.mode, w.tab, w.tokens.current())
    {
        // What waits of the token the selection is on, in full.
        let mut spans = vec![Span::raw("  ")];
        spans.extend(said(&token.to_claim, &token.names, w));
        frame.render_widget(Paragraph::new(Line::from(spans)), about);
    }

    // What can be done to the row the selection is on: the plugin's
    // actions, each with the key this view gives it.
    let (row_actions, reserved) = w.actions();
    if !row_actions.is_empty() && matches!(w.mode, Mode::Normal | Mode::Token(_)) && !w.facts {
        let keys = crate::action_keys(&row_actions, reserved);
        let mut spans = vec![Span::raw("  ")];
        for (action, key) in row_actions.iter().zip(keys) {
            // (On Waiting the keys are the screen's own: a, d, c.)
            if matches!(w.mode, Mode::Token(_)) {
                spans.push(Span::styled(format!("{key} "), HEAD));
            }
            spans.push(Span::styled(
                format!("{}   ", action.label),
                if action.primary {
                    Style::new().add_modifier(Modifier::BOLD)
                } else {
                    DIM
                },
            ));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), actions);
    }

    // The foot: the command line, or what the last command came to.
    let below = match w.tab {
        Tab::Balances => more(&w.tokens),
        Tab::Subs => more(&w.accounts),
        Tab::Waiting => more(&w.waiting),
        Tab::Activity => more(&w.activity),
        Tab::Requests => more(&w.requests),
        Tab::Issuer => more(&w.owned),
        Tab::Permissions => more(&w.permissions),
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
            // (A name in what the plugin said is marked; the rest keeps
            // the line's colour.)
            let mut spans = vec![Span::raw(" ")];
            spans.extend(
                said(&w.message, &w.message_names, w)
                    .into_iter()
                    .map(|span| {
                        if span.style == NAME {
                            span
                        } else {
                            span.style(style)
                        }
                    }),
            );
            if !below.is_empty() {
                spans.push(Span::styled(format!("   {below}"), DIM));
            }
            frame.render_widget(Paragraph::new(Line::from(spans)), foot);
        }
    }

    match &w.mode {
        Mode::Form(ticket) => form(frame, body, ticket, w),
        Mode::Token(t) => {
            token(frame, body, w);
            if w.facts {
                facts(frame, body, w, t);
            }
        }
        _ => {}
    }
}
