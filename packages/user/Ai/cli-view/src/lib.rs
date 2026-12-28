//! The terminal can review one text call on behalf of its actual originating
//! plugin. Model sharing is separate, and never implied by a call approval.
use ai_client_api::provider;
use pcp::term::{self, view::ApiHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, envelope, Result};
use ratatui::{
    style::{Color, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use serde_json::Value;
use std::cell::RefCell;

#[derive(Default)]
struct Panel {
    screen: Option<Screen>,
    rows: Vec<String>,
    offset: usize,
    help: bool,
    loading: bool,
    request: Option<String>,
    text_request: bool,
    confirm: String,
}
thread_local! { static PANEL: RefCell<Panel> = RefCell::new(Panel::default()); }
fn with<T>(f: impl FnOnce(&mut Panel) -> T) -> T {
    PANEL.with(|p| f(&mut p.borrow_mut()))
}

// Fail closed on sharing prompts, unfamiliar scopes, mismatched connections
// and requests for tools or images. This view authorizes only plain chat.
fn review(v: &Value) -> Option<Vec<String>> {
    let scope = &v["scope"];
    let connection = &v["connection"];
    if !v["kind"].is_null()
        || scope["format"] != "chat"
        || scope["images"] != false
        || scope["tools"] != false
        || connection["ready"] != true
        || ["provider", "model", "connection"]
            .into_iter()
            .any(|k| !scope[k].as_str().is_some_and(|s| !s.is_empty()) || scope[k] != connection[k])
    {
        return None;
    }
    let app = scope["app"].as_str()?;
    if !envelope::valid_app(app) || app == ai_client_api::SERVICE {
        return None;
    }
    let user = v["user"].as_str()?;
    let origin = connection["origin"].as_str()?;
    let purpose = scope["purpose"].as_str()?;
    if [origin, purpose, user].iter().any(|s| s.is_empty()) {
        return None;
    }
    Some(vec![
        format!("@{app} asks to use AI as @{}", user.escape_debug()),
        format!(
            "Model    {}/{}",
            scope["provider"].as_str()?.escape_debug(),
            scope["model"].as_str()?.escape_debug()
        ),
        format!("Server   {}", origin.escape_debug()),
        format!("Purpose  \"{}\"", purpose.escape_debug()),
        format!("Requested text payload   {} bytes", v["bytes"].as_u64()?),
        "One text call in this scope within 60 seconds. Provider charges may apply.".into(),
        "No tools or images. Type allow and press Enter, or press Esc to decline.".into(),
    ])
}

fn draw() {
    let hint = with(|p| {
        let screen = p.screen.as_mut()?;
        let title = if p.request.is_some() {
            "AI permission"
        } else if p.help {
            "AI commands"
        } else {
            "Saved AI models"
        };
        screen.draw(|frame| {
            let mut lines = vec![Line::styled(title, Style::new().fg(Color::LightCyan))];
            if p.loading {
                lines.push(Line::from("Loading…"));
            } else {
                lines.extend(p.rows.iter().skip(p.offset).map(|s| Line::from(s.as_str())));
                if p.text_request {
                    lines.push(Line::styled(
                        format!("> {}_", p.confirm),
                        Style::new().fg(Color::LightYellow),
                    ));
                }
            }
            frame.render_widget(
                Paragraph::new(lines).wrap(Wrap { trim: false }),
                frame.area(),
            );
        });
        Some(if p.request.is_some() {
            "↑↓ scroll   Esc decline"
        } else {
            "↑↓ scroll   ? commands or models   r refresh   Esc close"
        })
    });
    if let Some(s) = hint {
        term::client().hint(s.into());
    }
}

async fn refresh() {
    let help = with(|p| {
        p.loading = true;
        p.offset = 0;
        p.help
    });
    draw();
    let rows = if help {
        provider().cmd_help().await
    } else {
        provider().cmd_models().await
    };
    with(|p| {
        if p.request.is_some() {
            return;
        }
        p.loading = false;
        p.rows = match rows {
            Ok(progress) => progress.lines,
            Err(err) => vec![err.text().to_string()],
        };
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
                p.request.is_none()
            }
        });
        if first {
            refresh().await;
        } else {
            draw();
        }
        Ok(())
    }
    async fn present(&self, route: String, request: String) -> Result<()> {
        if route != "request" || request.is_empty() {
            return Ok(());
        }
        with(|p| {
            p.request = Some(request.clone());
            p.confirm.clear();
            p.offset = 0;
            p.loading = true;
            p.text_request = false;
        });
        draw();
        let details = provider()
            .request(request.clone())
            .await
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .and_then(|v| review(&v));
        with(|p| {
            if p.request.as_ref() != Some(&request) {
                return;
            }
            p.loading = false;
            p.text_request = details.is_some();
            p.rows = details.unwrap_or_else(|| {
                vec![
                    "This request cannot be approved here. Esc closes it without granting access."
                        .into(),
                    "Use clpsi ai share APP PROVIDER/MODEL to manage model sharing.".into(),
                ]
            });
        });
        draw();
        Ok(())
    }
    async fn key(&self, key: Key) -> Result<()> {
        let pending = with(|p| p.request.clone());
        match key.code.as_str() {
            _ if with(|p| p.loading) => return Ok(()),
            "Up" => with(|p| p.offset = p.offset.saturating_sub(1)),
            "Down" => with(|p| p.offset = (p.offset + 1).min(p.rows.len().saturating_sub(1))),
            code if pending.is_some() && with(|p| p.text_request) => {
                let allow = code == "Enter" && with(|p| p.confirm == "allow");
                if allow || code == "Esc" {
                    let id = pending.unwrap();
                    with(|p| {
                        p.loading = true;
                        p.confirm.clear();
                    });
                    let result = provider().decide(id.clone(), u32::from(allow), 60).await;
                    with(|p| {
                        if p.request.as_ref() != Some(&id) {
                            return;
                        }
                        p.loading = false;
                        p.offset = 0;
                        p.text_request = false;
                        p.rows = vec![if result.is_err() {
                            "Request expired or unavailable."
                        } else {
                            "Decision recorded."
                        }
                        .into()];
                    });
                } else if code == "Backspace" {
                    with(|p| {
                        p.confirm.pop();
                    });
                } else if !key.ctrl && !key.alt && code.len() == 1 {
                    with(|p| {
                        if p.confirm.len() < 5 {
                            p.confirm.push_str(code);
                        }
                    });
                }
            }
            "Esc" | "q" => term::client().quit(),
            _ if pending.is_some() => return Ok(()),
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
    use serde_json::json;
    #[test]
    fn consent_only_for_matching_one_call_text_scope() {
        let v = json!({"user":"alice","bytes":133,
            "scope":{"provider":"openai","model":"test","connection":"c1","app":"editor",
                     "format":"chat","tools":false,"images":false,"purpose":"question"},
            "connection":{"provider":"openai","model":"test","connection":"c1","ready":true,"origin":"https://api.openai.com"}});
        let lines = review(&v).unwrap();
        assert!(lines[0].contains("@editor") && lines[0].contains("@alice"));
        assert!(lines[1].contains("openai/test"));
        for key in ["tools", "images"] {
            let mut bad = v.clone();
            bad["scope"][key] = json!(true);
            assert!(review(&bad).is_none());
        }
        let mut bad = v.clone();
        bad["connection"]["connection"] = json!("other");
        assert!(review(&bad).is_none());
        let mut bad = v;
        bad["kind"] = json!("share");
        assert!(review(&bad).is_none());
    }
}
