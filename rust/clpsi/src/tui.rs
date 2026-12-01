//! An app on the terminal: its view in its region, clpsi's frame around it,
//! the keyboard and mouse to whoever they belong to.
//!
//! Interactive, on the real terminal with crossterm; or headless, for tests
//! and scripts: a list of keys in, the screen as text out.

use crate::driver::{Answer, Driver};
use crate::screen::{self, Chrome, Grid};
use anyhow::{bail, Result};
use crossterm::event::{self as ct, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind};
use psibase_client_plugin::envelope::view_address;
use psibase_client_plugin::term::{self, Key, Mouse};
use std::io::Write;
use std::time::{Duration, Instant};

pub struct App {
    pub driver: Driver,
    service: String,
    view: String,
    network: String,
    size: (u16, u16),
    selected: usize,
    typed: String,
}

impl App {
    /// Starts an app: its client plugin, then its view.
    pub fn start(mut driver: Driver, service: &str, network: &str, size: (u16, u16)) -> Result<App> {
        let plugin = driver.apps.plugin(service)?.start()?;
        driver.broker.add_plugin(service, Box::new(plugin));
        let view = driver.apps.view(service)?.start()?;
        driver.broker.add_view(service, Box::new(view));
        let mut app = App {
            driver,
            service: service.to_string(),
            view: view_address(service),
            network: network.to_string(),
            size: (0, 0),
            selected: 0,
            typed: String::new(),
        };
        app.resize(size);
        Ok(app)
    }

    pub fn resize(&mut self, size: (u16, u16)) {
        if size == self.size {
            return;
        }
        self.size = size;
        let (_, _, cols, rows) = screen::view_region(size.0, size.1);
        self.driver.broker.notify(&self.view, "resize", psio::to_pssz(&(cols, rows)));
        self.driver.settle();
    }

    /// A key: to the open question if there is one, and to nobody else then;
    /// otherwise to the view.
    pub fn key(&mut self, key: Key) {
        let Some(question) = self.driver.question() else {
            self.driver.broker.notify(&self.view, "key", psio::to_pssz(&(key,)));
            self.driver.settle();
            return;
        };
        let choices = question.choices().len();
        let secret = question.is_secret();
        let answer = match key.code.as_str() {
            "Esc" => Some(Answer::Dismiss),
            "Enter" if secret => Some(Answer::Text(std::mem::take(&mut self.typed))),
            "Enter" => Some(Answer::Choice(self.selected)),
            "Backspace" if secret => {
                self.typed.pop();
                None
            }
            "Up" if !secret => {
                self.selected = self.selected.saturating_sub(1);
                None
            }
            "Down" | "Tab" if !secret => {
                self.selected = (self.selected + 1).min(choices.saturating_sub(1));
                None
            }
            code if secret && code.chars().count() == 1 && !key.ctrl => {
                self.typed.push_str(code);
                None
            }
            code if !secret && code.len() == 1 => {
                // A number picks a choice; it is still confirmed with Enter.
                if let Some(n) = code.chars().next().and_then(|c| c.to_digit(10)).filter(|n| *n >= 1 && *n as usize <= choices) {
                    self.selected = n as usize - 1;
                }
                None
            }
            _ => None,
        };
        if let Some(answer) = answer {
            self.selected = 0;
            self.typed.clear();
            self.driver.answer(answer);
        }
    }

    pub fn mouse(&mut self, kind: &str, x: u16, y: u16) {
        if self.driver.question().is_some() {
            return;
        }
        let (vx, vy, cols, rows) = screen::view_region(self.size.0, self.size.1);
        if x < vx || y < vy || x >= vx + cols || y >= vy + rows {
            return;
        }
        let mouse = Mouse { kind: kind.to_string(), x: x - vx, y: y - vy };
        self.driver.broker.notify(&self.view, "mouse", psio::to_pssz(&(mouse,)));
        self.driver.settle();
    }

    pub fn grid(&self) -> Grid {
        let chrome = Chrome {
            app: &self.service,
            user: &self.driver.user,
            network: &self.network,
            connection: &self.driver.connection,
            block: self.driver.head.map(|h| h.block),
            hint: self.driver.hints.get(&self.service).map(String::as_str).unwrap_or(""),
            question: self.driver.question(),
            selected: self.selected,
            typed: &self.typed,
        };
        screen::compose(self.size.0, self.size.1, &chrome, self.driver.frames.get(&self.service))
    }
}

fn key_of(event: ct::KeyEvent) -> Option<Key> {
    let code = match event.code {
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "Enter".into(),
        KeyCode::Esc => "Esc".into(),
        KeyCode::Tab => "Tab".into(),
        KeyCode::BackTab => "BackTab".into(),
        KeyCode::Backspace => "Backspace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Up => "Up".into(),
        KeyCode::Down => "Down".into(),
        KeyCode::Left => "Left".into(),
        KeyCode::Right => "Right".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "PageUp".into(),
        KeyCode::PageDown => "PageDown".into(),
        KeyCode::F(n) => format!("F{n}"),
        _ => return None,
    };
    Some(Key {
        code,
        ctrl: event.modifiers.contains(KeyModifiers::CONTROL),
        alt: event.modifiers.contains(KeyModifiers::ALT),
    })
}

fn colour(color: term::Color) -> crossterm::style::Color {
    use crossterm::style::Color as C;
    match color >> 24 {
        1 => C::AnsiValue(color as u8),
        2 => C::Rgb { r: (color >> 16) as u8, g: (color >> 8) as u8, b: color as u8 },
        _ => match color {
            1 => C::Black,
            2 => C::DarkRed,
            3 => C::DarkGreen,
            4 => C::DarkYellow,
            5 => C::DarkBlue,
            6 => C::DarkMagenta,
            7 => C::DarkCyan,
            8 => C::Grey,
            9 => C::DarkGrey,
            10 => C::Red,
            11 => C::Green,
            12 => C::Yellow,
            13 => C::Blue,
            14 => C::Magenta,
            15 => C::Cyan,
            16 => C::White,
            _ => C::Reset,
        },
    }
}

/// Puts a grid on the terminal: the rows that changed.
fn paint(out: &mut impl Write, grid: &Grid, previous: Option<&Grid>) -> Result<()> {
    use crossterm::style::{Attribute, Print, SetAttribute, SetBackgroundColor, SetForegroundColor};
    use crossterm::{cursor, queue};
    let same_size = previous.map_or(false, |p| p.cols == grid.cols && p.rows == grid.rows);
    for y in 0..grid.rows {
        let row = |g: &Grid| g.cells[y as usize * g.cols as usize..(y as usize + 1) * g.cols as usize].to_vec();
        if same_size && previous.map(row) == Some(row(grid)) {
            continue;
        }
        queue!(out, cursor::MoveTo(0, y))?;
        let mut current: Option<(u32, u32, u16)> = None;
        for x in 0..grid.cols {
            let cell = grid.at(x, y);
            if cell.ch == '\0' {
                continue;
            }
            if current != Some((cell.fg, cell.bg, cell.style)) {
                queue!(out, SetAttribute(Attribute::Reset), SetForegroundColor(colour(cell.fg)), SetBackgroundColor(colour(cell.bg)))?;
                for (bit, attribute) in [
                    (term::style::BOLD, Attribute::Bold),
                    (term::style::DIM, Attribute::Dim),
                    (term::style::ITALIC, Attribute::Italic),
                    (term::style::UNDERLINE, Attribute::Underlined),
                    (term::style::REVERSE, Attribute::Reverse),
                ] {
                    if cell.style & bit != 0 {
                        queue!(out, SetAttribute(attribute))?;
                    }
                }
                current = Some((cell.fg, cell.bg, cell.style));
            }
            queue!(out, Print(cell.ch))?;
        }
    }
    queue!(out, SetAttribute(Attribute::Reset))?;
    match grid.cursor {
        Some((x, y)) => queue!(out, cursor::MoveTo(x, y), cursor::Show)?,
        None => queue!(out, cursor::Hide)?,
    }
    out.flush()?;
    Ok(())
}

/// Puts the terminal back however this ends.
struct Restore;

impl Drop for Restore {
    fn drop(&mut self) {
        let mut out = std::io::stdout();
        let _ = crossterm::execute!(
            out,
            ct::DisableMouseCapture,
            crossterm::terminal::LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

/// The app, full screen, until the user leaves it.
pub async fn interactive(driver: Driver, service: &str, network: &str) -> Result<()> {
    let size = crossterm::terminal::size()?;
    if size.0 == 0 || size.1 == 0 {
        bail!("this is not a terminal: for scripts there are `clpsi call` and `clpsi open --headless`");
    }
    let mut app = App::start(driver, service, network, size)?;
    crossterm::terminal::enable_raw_mode()?;
    let _restore = Restore;
    let mut out = std::io::stdout();
    crossterm::execute!(out, crossterm::terminal::EnterAlternateScreen, ct::EnableMouseCapture)?;

    // The terminal is read on a thread of its own.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        while let Ok(event) = ct::read() {
            if tx.send(event).is_err() {
                break;
            }
        }
    });

    let mut shown: Option<Grid> = None;
    loop {
        if app.driver.quit {
            return Ok(());
        }
        let grid = app.grid();
        if shown.as_ref() != Some(&grid) {
            paint(&mut out, &grid, shown.as_ref())?;
            shown = Some(grid);
        }
        // Whichever comes first: the terminal, or the network and the socket.
        tokio::select! {
            _ = app.driver.step(Duration::from_millis(250)) => {}
            event = rx.recv() => {
                let Some(event) = event else { return Ok(()) };
                if terminal_event(&mut app, event) {
                    return Ok(());
                }
                while let Ok(event) = rx.try_recv() {
                    if terminal_event(&mut app, event) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

/// One event of the terminal. `true`: the user leaves.
fn terminal_event(app: &mut App, event: ct::Event) -> bool {
    match event {
        ct::Event::Key(key) if key.kind != KeyEventKind::Release => {
            // clpsi's own keys: no view sees them.
            if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('q')) {
                return true;
            }
            if let Some(key) = key_of(key) {
                app.key(key);
            }
        }
        ct::Event::Mouse(mouse) => {
            let kind = match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => "down",
                MouseEventKind::Up(MouseButton::Left) => "up",
                MouseEventKind::ScrollUp => "scroll-up",
                MouseEventKind::ScrollDown => "scroll-down",
                _ => return false,
            };
            app.mouse(kind, mouse.column, mouse.row);
        }
        ct::Event::Resize(cols, rows) => app.resize((cols, rows)),
        _ => {}
    }
    false
}

/// Lets the session run until nothing has happened for `quiet`, at most `limit`.
async fn idle(app: &mut App, quiet: Duration, limit: Duration) {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if !app.driver.step(quiet).await {
            break;
        }
    }
}

/// The app with no terminal: `script` is keys and waits, separated by
/// spaces; the screen as text is written where a `dump` says, and at the end.
///
/// ```text
/// a  :  Enter Esc Tab Up Down Left Right Backspace Space PageDown ...   a key
/// text:alice                       the characters, one key each
/// wait:500                         let 500 ms pass
/// until:105.0000                   wait until the screen shows this text (at most 30 s)
/// gone:Sending                     wait until the screen no longer shows it
/// dump                             write the screen now
/// colours                          write where clpsi's reserved colour is
/// ```
pub async fn headless(driver: Driver, service: &str, network: &str, size: (u16, u16), script: &str) -> Result<()> {
    let mut app = App::start(driver, service, network, size)?;
    let mut out = std::io::stdout();
    idle(&mut app, Duration::from_millis(150), Duration::from_secs(5)).await;
    for token in script.split_whitespace() {
        if let Some(ms) = token.strip_prefix("wait:") {
            let end = Instant::now() + Duration::from_millis(ms.parse()?);
            while Instant::now() < end {
                app.driver.step(end - Instant::now()).await;
            }
        } else if let Some(text) = token.strip_prefix("until:").or_else(|| token.strip_prefix("gone:")) {
            let want = token.starts_with("until:");
            let text = text.replace('_', " ");
            let end = Instant::now() + Duration::from_secs(30);
            while app.grid().to_text().contains(&text) != want {
                if Instant::now() >= end {
                    write!(out, "{}", app.grid().to_text())?;
                    bail!("the screen never {} `{text}`", if want { "showed" } else { "lost" });
                }
                app.driver.step(Duration::from_millis(100)).await;
            }
        } else if token == "dump" {
            writeln!(out, "{}----", app.grid().to_text())?;
        } else if token == "colours" {
            writeln!(out, "{}----", app.grid().reserved_map())?;
        } else if let Some(text) = token.strip_prefix("text:") {
            for ch in text.chars() {
                let ch = if ch == '_' { ' ' } else { ch };
                app.key(Key { code: ch.to_string(), ctrl: false, alt: false });
            }
        } else {
            let code = match token {
                "Space" => " ".to_string(),
                other => other.to_string(),
            };
            app.key(Key { code, ctrl: false, alt: false });
        }
        idle(&mut app, Duration::from_millis(60), Duration::from_secs(2)).await;
        if app.driver.quit {
            break;
        }
    }
    write!(out, "{}", app.grid().to_text())?;
    Ok(())
}
