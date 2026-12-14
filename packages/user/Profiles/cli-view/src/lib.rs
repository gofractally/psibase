//! Profiles on a terminal: `profiles`'s `/cli/cli.wasm`.
//!
//! Two things: what the user says of themselves (and changing it), and
//! which apps were let read profiles (and taking that back). It asks its
//! own app's plugin and reads again when the plugin says something changed.

use profiles_client_api::{self as api, events::ApiHandler as EventsHandler};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    mine: Option<api::Profile>,
    /// The user's preferred provider (a node's origin); empty: none named.
    /// Shown here; it is changed on Profiles' page.
    provider: String,
    granted: Vec<api::Granted>,
    more: bool,
    selected: usize,
    /// Editing: the display name and the words, and which is typed into.
    edit: Option<([String; 2], usize)>,
    /// A request the client presented this view for: another app asks to
    /// read profiles, and the user decides here.
    asking: Option<api::Asking>,
    /// The requests that wait for a decision.
    waiting: Vec<api::Asking>,
    message: String,
    failed: bool,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book::default());
    static READ: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with(|b| f(&mut b.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

const HINT: &str = "e edit your profile   ↑↓ an app   x take its permission back   Esc leave";
const EDIT_HINT: &str = "Tab the other field   Enter save   Esc cancel";
const ASK_HINT: &str = "a allow   d decline";

fn when(seconds: u64) -> String {
    // Days since 1970 to a date (civil-from-days), for "since".
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        screen.draw(|frame| {
            let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
            let dim = Style::new().fg(Color::DarkGray);
            let area = frame.area();
            // A request to decide: the whole screen is this, explained by
            // Profiles, which is the one that knows what is asked of it.
            if let Some(ask) = &b.asking {
                let app = ask.app.as_str();
                let bold = Style::new().add_modifier(Modifier::BOLD);
                let lines = vec![
                    Line::styled(format!("{app} asks to read profiles"), head),
                    Line::from(""),
                    Line::from(format!("  The app {app} asks Profiles to let it read people's profiles:")),
                    Line::from("    their display name, the words they wrote about themselves, their picture."),
                    Line::from(format!("  It asked while you were in the app {} (it wanted the profile of {}).", ask.origin, ask.account)),
                    Line::from(""),
                    Line::from(format!("  If you allow it, Profiles remembers: {app} is not asked about again,")),
                    Line::from("  and you can take it back here, in Profiles, at any time."),
                    Line::from(format!("  If you decline, {app} shows plain account names.")),
                    Line::from(""),
                    Line::styled(format!("  a   Allow {app} to read profiles"), bold),
                    Line::styled("  d   Decline", bold),
                    Line::from(""),
                    Line::styled(format!("  {}", b.message), Style::new().fg(if b.failed { Color::LightRed } else { Color::Green })),
                ];
                // The two answers can be pointed at (lines 10 and 11).
                for (line, key) in [(10u16, "a"), (11u16, "d")] {
                    if line < area.height {
                        term::hit(ratatui::layout::Rect::new(area.x, area.y + line, area.width, 1), key);
                    }
                }
                frame.render_widget(Paragraph::new(lines), area);
                return;
            }
            let mut hits: Vec<(usize, String)> = Vec::new();
            let mut lines = vec![Line::styled("Your profile", head)];
            let mut cursor = None;
            match (&b.edit, &b.mine) {
                (Some((fields, focus)), _) => {
                    lines.push(Line::from(format!("  Display name   {}", fields[0])));
                    lines.push(Line::from(format!("  About you      {}", fields[1])));
                    cursor = Some((17 + fields[*focus].chars().count() as u16, 1 + *focus as u16));
                }
                (None, None) => lines.push(Line::styled("  …", dim)),
                (None, Some(mine)) => {
                    // The profile's lines: pointing at them edits it.
                    for line in 1..=3 {
                        hits.push((line, "e".to_string()));
                    }
                    let or = |text: &str| if text.is_empty() { "(none)".to_string() } else { text.to_string() };
                    lines.push(Line::from(format!("  Account        {}", mine.account)));
                    lines.push(Line::from(format!("  Display name   {}", or(&mine.display_name))));
                    lines.push(Line::from(format!("  About you      {}", or(&mine.bio))));
                    lines.push(Line::from(format!("  Provider       {}", or(&b.provider))));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::styled("Apps you let read profiles (names, words, pictures)", head));
            if b.granted.is_empty() {
                lines.push(Line::styled("  None. An app that wants to is asked about, once.", dim));
            }
            for (i, granted) in b.granted.iter().enumerate() {
                let mark = if i == b.selected { "▸" } else { " " };
                let style = if i == b.selected { Style::new().add_modifier(Modifier::BOLD) } else { Style::new() };
                hits.push((lines.len(), format!("row:{i}")));
                lines.push(Line::styled(format!("{mark} {:<14} since {}", granted.app, when(granted.since)), style));
            }
            if b.more {
                lines.push(Line::styled("  and more", dim));
            }
            if !b.waiting.is_empty() {
                lines.push(Line::from(""));
                lines.push(Line::styled("Waiting for your decision", head));
                for ask in &b.waiting {
                    hits.push((lines.len(), "r".to_string()));
                    lines.push(Line::from(format!("  {} asks to read profiles   (r: decide)", ask.app)));
                }
            }
            lines.push(Line::from(""));
            let colour = if b.failed { Color::LightRed } else { Color::Green };
            lines.push(Line::styled(format!("  {}", b.message), Style::new().fg(colour)));
            for (line, key) in hits {
                if (line as u16) < area.height {
                    term::hit(ratatui::layout::Rect::new(area.x, area.y + line as u16, area.width, 1), key);
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x, area.y + y));
                }
            }
        });
        b.screen = Some(screen);
    });
}

fn say(result: Result<String>) {
    with(|b| match result {
        Ok(text) => {
            b.message = text;
            b.failed = false;
        }
        Err(error) => {
            b.message = error.text().to_string();
            b.failed = true;
        }
    });
    redraw();
}

/// Everything shown, read again. One read in flight; the newest wins.
async fn load() -> Result<()> {
    let watcher = READ.with(Watcher::clone);
    watcher
        .run(|| async {
            let mine = plugin().my_profile().await?;
            let provider = plugin().provider(mine.account.clone()).await?;
            let granted = plugin().permissions(Page::first(20)).await?;
            let waiting = plugin().requests(Page::first(20)).await?;
            with(|b| {
                b.waiting = waiting.edges.into_iter().map(|e| e.node).collect();
                b.mine = Some(mine);
                b.provider = provider;
                b.more = granted.page_info.has_next_page;
                b.granted = granted.edges.into_iter().map(|e| e.node).collect();
                b.selected = b.selected.min(b.granted.len().saturating_sub(1));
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

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|b| match &mut b.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                b.screen = Some(Screen::new(cols, rows));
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

    async fn present(&self, _route: String, request: String) -> Result<()> {
        // The client brought this view to the front for a request: what it
        // is, the plugin recorded when the other app asked.
        match plugin().pending_request(request).await {
            Ok(Some(asking)) => {
                with(|b| {
                    b.asking = Some(asking);
                    b.message.clear();
                    b.failed = false;
                });
                term::client().hint(ASK_HINT.to_string());
            }
            Ok(None) => say(Ok("That request was decided already.".to_string())),
            Err(error) => say(Err(error)),
        }
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        let code = key.code.as_str();
        if let Some(asking) = with(|b| b.asking.clone()) {
            let allow = match code {
                "a" => true,
                "d" | "Esc" => false,
                _ => return Ok(()),
            };
            with(|b| b.asking = None);
            let result = plugin().answer_request(asking.id.clone(), allow).await;
            say(result.map(|_| match allow {
                true => format!("{} may read profiles", asking.app),
                false => format!("{} may not read profiles", asking.app),
            }));
            term::client().hint(HINT.to_string());
            reload().await;
            return Ok(());
        }
        if with(|b| b.edit.is_some()) {
            match code {
                "Esc" => with(|b| b.edit = None),
                "Tab" | "Up" | "Down" | "BackTab" => with(|b| {
                    if let Some((_, focus)) = &mut b.edit {
                        *focus = 1 - *focus;
                    }
                }),
                "Enter" => {
                    let Some((fields, _)) = with(|b| b.edit.take()) else {
                        return Ok(());
                    };
                    say(Ok("Saving…".to_string()));
                    let [name, bio] = fields;
                    let result = plugin()
                        .save(
                            Some(api::Words {
                                display_name: name,
                                bio,
                            }),
                            None,
                        )
                        .await;
                    say(result.map(|id| {
                        format!(
                            "Saved  ·  transaction {}…",
                            id.chars().take(12).collect::<String>()
                        )
                    }));
                    reload().await;
                }
                "Backspace" => with(|b| {
                    if let Some((fields, focus)) = &mut b.edit {
                        fields[*focus].pop();
                    }
                }),
                c if c.chars().count() == 1 && !key.ctrl => with(|b| {
                    if let Some((fields, focus)) = &mut b.edit {
                        fields[*focus].push_str(c);
                    }
                }),
                _ => {}
            }
            term::client()
                .hint(with(|b| if b.edit.is_some() { EDIT_HINT } else { HINT }).to_string());
            redraw();
            return Ok(());
        }
        match code {
            "Esc" | "q" => term::client().quit(),
            "e" => {
                with(|b| {
                    let mine = b.mine.clone().unwrap_or_default();
                    b.edit = Some(([mine.display_name, mine.bio], 0));
                });
                term::client().hint(EDIT_HINT.to_string());
            }
            // A granted app pointed at: selected (x then takes it back).
            row if row.starts_with("row:") => {
                if let Ok(row) = row[4..].parse::<usize>() {
                    with(|b| b.selected = row.min(b.granted.len().saturating_sub(1)));
                }
            }
            "Up" | "k" => with(|b| b.selected = b.selected.saturating_sub(1)),
            "Down" | "j" => {
                with(|b| b.selected = (b.selected + 1).min(b.granted.len().saturating_sub(1)))
            }
            "r" => {
                // A request that waited (it could not be presented when it
                // was made): decide it now.
                if let Some(asking) = with(|b| b.waiting.first().cloned()) {
                    with(|b| b.asking = Some(asking));
                    term::client().hint(ASK_HINT.to_string());
                }
            }
            "x" => {
                if let Some(app) = with(|b| b.granted.get(b.selected).map(|g| g.app.clone())) {
                    let result = plugin().revoke(app.clone()).await;
                    say(result.map(|_| {
                        format!(
                            "{app} may no longer read profiles: it is asked about again next time"
                        )
                    }));
                    reload().await;
                }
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

impl EventsHandler for View {
    async fn permission_changed(&self, _app: String) -> Result<()> {
        reload().await;
        Ok(())
    }
    async fn profile_changed(&self) -> Result<()> {
        reload().await;
        Ok(())
    }
    async fn requests_changed(&self) -> Result<()> {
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
