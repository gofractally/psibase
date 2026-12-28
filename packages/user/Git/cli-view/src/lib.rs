//! A read-only terminal view over the same owner commands as the CLI.
use git_client_api::{api, SERVICE};
use pcp::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, envelope, Remote, Result};
use ratatui::{
    style::{Color, Style},
    text::Line,
    widgets::Paragraph,
};
use std::cell::RefCell;

#[derive(Default)]
struct Browser {
    screen: Option<Screen>,
    repository: Option<String>,
    rows: Vec<String>,
    selected: usize,
    loading: bool,
    notice: String,
}

thread_local! { static BROWSER: RefCell<Browser> = RefCell::new(Browser::default()); }
fn with<T>(f: impl FnOnce(&mut Browser) -> T) -> T {
    BROWSER.with(|b| f(&mut b.borrow_mut()))
}

fn draw() {
    with(|b| {
        let Some(screen) = b.screen.as_mut() else {
            return;
        };
        screen.draw(|frame| {
            let title = match &b.repository {
                Some(repo) => format!(" Git   /   {repo}   /   History"),
                None => " Git   /   Local repositories".to_string(),
            };
            let accent = Style::new().fg(Color::LightCyan);
            let mut lines = vec![Line::styled(title, accent)];
            if !b.notice.is_empty() {
                lines.push(Line::from(format!(" {}", b.notice)));
            } else {
                let height = (frame.area().height as usize).saturating_sub(2);
                let start = (b.selected + 1).saturating_sub(height);
                for (i, row) in b.rows.iter().enumerate().skip(start).take(height) {
                    lines.push(if i == b.selected {
                        Line::styled(format!(" > {row}"), accent)
                    } else {
                        Line::from(format!("   {row}"))
                    });
                }
            }
            lines.push(Line::styled(
                " Run clpsi git help for commands.",
                Style::new().fg(Color::DarkGray),
            ));
            frame.render_widget(Paragraph::new(lines), frame.area());
        });
    });
    term::client().hint("↑↓ move   Enter history   r refresh   Esc back   q quit".into());
}

async fn refresh() {
    let repo = with(|b| {
        b.loading = true;
        b.notice = "Loading…".into();
        b.repository.clone()
    });
    draw();
    let git = api::Proxy(Remote::new(SERVICE));
    let result = match repo {
        None => git.cmd_repositories().await,
        Some(name) => git.cmd_history(name).await,
    };
    with(|b| {
        b.loading = false;
        b.rows.clear();
        b.notice = match result {
            Err(err) => err.text().to_string(),
            Ok(progress) if progress.lines.is_empty() && b.repository.is_none() => {
                "No repositories yet. Run clpsi git create NAME.".into()
            }
            Ok(progress) if progress.lines.is_empty() => "No commits yet.".into(),
            Ok(progress) => {
                b.rows = progress.lines;
                String::new()
            }
        };
        b.selected = b.selected.min(b.rows.len().saturating_sub(1));
    });
    draw();
}

impl Browser {
    fn navigate(&mut self, code: &str) -> bool {
        match code {
            "Up" => self.selected = self.selected.saturating_sub(1),
            "Down" if self.selected + 1 < self.rows.len() => self.selected += 1,
            "Enter" if self.repository.is_none() && !self.rows.is_empty() => {
                self.repository = Some(self.rows[self.selected].clone());
                self.selected = 0;
                return true;
            }
            "Esc" | "Left" if self.repository.is_some() => {
                self.repository = None;
                self.selected = 0;
                return true;
            }
            "r" => return true,
            _ => {}
        }
        false
    }
}

struct View;
impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|b| match b.screen.as_mut() {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                b.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        if first {
            refresh().await;
        } else {
            draw();
        }
        Ok(())
    }
    async fn present(&self, _route: String, _request: String) -> Result<()> {
        draw();
        Ok(())
    }
    async fn key(&self, key: Key) -> Result<()> {
        if key.code == "q" || (key.code == "Esc" && with(|b| b.repository.is_none())) {
            term::client().quit();
        } else if with(|b| !b.loading && b.navigate(&key.code)) {
            refresh().await;
        } else {
            draw();
        }
        Ok(())
    }
    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}

pcp::export! {
    contract: 2,
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else { Ok(Vec::new()) }
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_and_populated_navigation() {
        let mut b = Browser::default();
        assert!(!b.navigate("Enter"));
        b.rows = vec!["one".into(), "pside/two".into()];
        for _ in 0..3 {
            b.navigate("Down");
        }
        assert!(b.navigate("Enter"));
        assert_eq!(b.repository.as_deref(), Some("pside/two"));
        assert_eq!(b.selected, 0);
        assert!(!b.navigate("Enter"));
        assert!(b.navigate("Esc"));
        assert!(b.repository.is_none());
    }
}
