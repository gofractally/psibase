//! A local inventory. Opening this view never starts a network request.
use github_client_api::{api, SERVICE};
use pcp::term::{self, view::ApiHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, envelope, Remote, Result};
use ratatui::{
    style::{Color, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::cell::RefCell;

#[derive(Default)]
struct Panel {
    screen: Option<Screen>,
    rows: Vec<String>,
    help: bool,
    offset: usize,
    loading: bool,
}
thread_local! { static PANEL: RefCell<Panel> = RefCell::new(Panel::default()); }
fn with<T>(f: impl FnOnce(&mut Panel) -> T) -> T {
    PANEL.with(|p| f(&mut p.borrow_mut()))
}
fn draw() {
    with(|p| {
        let Some(screen) = p.screen.as_mut() else {
            return;
        };
        screen.draw(|frame| {
            let title = if p.help {
                "GitHub commands"
            } else {
                "Saved GitHub connections"
            };
            let mut lines = vec![Line::styled(title, Style::new().fg(Color::LightCyan))];
            if p.loading {
                lines.push(Line::from("Loading…"));
            } else {
                lines.extend(p.rows.iter().skip(p.offset).map(|s| Line::from(s.as_str())));
            }
            frame.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                frame.area(),
            );
        });
    });
    term::client().hint("↑↓ scroll   ? commands or connections   r refresh   Esc close".into());
}
async fn refresh() {
    let help = with(|p| {
        p.loading = true;
        p.offset = 0;
        p.help
    });
    draw();
    let github = api::Proxy(Remote::new(SERVICE));
    let rows = if help {
        github.cmd_help().await
    } else {
        github.cmd_connections().await
    };
    with(|p| {
        p.rows = match rows {
            Ok(progress) => progress.lines,
            Err(err) => vec![err.text().to_string()],
        };
        p.loading = false;
    });
    draw();
}

struct View;
impl ApiHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|p| {
            if let Some(screen) = p.screen.as_mut() {
                screen.resize(cols, rows);
                false
            } else {
                p.screen = Some(Screen::new(cols, rows));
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
    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            "Esc" | "q" => term::client().quit(),
            _ if with(|p| p.loading) => return Ok(()),
            "Up" => with(|p| p.offset = p.offset.saturating_sub(1)),
            "Down" => with(|p| p.offset = (p.offset + 1).min(p.rows.len().saturating_sub(1))),
            "r" | "?" => {
                if key.code == "?" {
                    with(|p| p.help = !p.help);
                }
                refresh().await;
                return Ok(());
            }
            _ => return Ok(()),
        }
        draw();
        Ok(())
    }
    async fn present(&self, _route: String, _request: String) -> Result<()> {
        draw();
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
