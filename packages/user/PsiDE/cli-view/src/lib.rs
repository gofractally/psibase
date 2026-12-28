//! Interactive terminal for the same commands exported by the PsiDE plugin.
//! The host picks the output location and the plugin writes the ZIP.
#[path = "../../starter_names.rs"]
mod starter_names;

use pcp::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, command::Progress, envelope, Error, Remote, Result};
use ratatui::{
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::cell::RefCell;

const TOOLS: &str = " F1 Help   F2 Audit   F3 Dependencies   F4 SDK   F5 Tickets tests";
const STARTERS: [(&str, &str, &str); 3] = [
    ("react", "React    TypeScript and CSS", ""),
    ("rust", "Rust     Freestanding Wasm module with React", "rs"),
    ("cpp", "C++      Freestanding Wasm module with React", "cpp"),
];

#[derive(Default)]
struct Wizard {
    screen: Option<Screen>,
    name: String,
    selected: usize,
    notice: String,
    details: bool,
    saving: bool,
    output: Option<(&'static str, Vec<String>)>,
    scroll: u16,
}

thread_local! { static WIZARD: RefCell<Wizard> = RefCell::new(Wizard::default()); }

fn with<T>(f: impl FnOnce(&mut Wizard) -> T) -> T {
    WIZARD.with(|state| f(&mut state.borrow_mut()))
}

fn draw() {
    with(|w| {
        let Some(screen) = w.screen.as_mut() else {
            return;
        };
        screen.draw(|frame| {
            let title = Style::new()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD);
            let key = Style::new().fg(Color::LightCyan);
            if let Some((label, lines)) = &w.output {
                let mut rows = vec![
                    Line::styled(format!(" PsiDE    /    {label}"), title),
                    Line::styled(TOOLS, key),
                    Line::from(""),
                ];
                let limit = lines.len().saturating_sub(1);
                w.scroll = w.scroll.min(u16::try_from(limit).unwrap_or(u16::MAX));
                rows.extend(
                    lines
                        .iter()
                        .skip(w.scroll as usize)
                        .map(|s| Line::from(format!(" {s}"))),
                );
                frame.render_widget(
                    Paragraph::new(rows).wrap(Wrap { trim: false }),
                    frame.area(),
                );
                return;
            }
            let mut rows = vec![
                Line::styled(" PsiDE    /    New project", title),
                Line::styled(TOOLS, key),
                Line::from(""),
            ];
            for (i, (_, label, _)) in STARTERS.iter().enumerate() {
                rows.push(if i == w.selected {
                    Line::styled(format!(" > {label}"), key)
                } else {
                    Line::from(format!("   {label}"))
                });
            }
            let (template, _, module) = STARTERS[w.selected];
            rows.push(Line::from(""));
            rows.push(Line::styled(format!(" App account   @{}_", w.name), key));
            rows.push(Line::from(""));
            if !w.notice.is_empty() {
                rows.push(Line::styled(
                    format!(" {}", w.notice),
                    Style::new().fg(Color::LightYellow),
                ));
            } else if w.name.is_empty() {
                rows.push(Line::from(" Type a name such as myapp to begin."));
            } else {
                rows.push(Line::from(format!(" Enter to save {}.zip", w.name)));
            }
            rows.push(Line::from(""));
            let example = if envelope::valid_app(&w.name) {
                w.name.as_str()
            } else {
                "myapp"
            };
            if w.details {
                rows.push(Line::styled(" Starter files", title));
                if module.is_empty() {
                    rows.extend([
                        Line::from(" src/main.tsx           React interface"),
                        Line::from(" src/style.css          Colors and layout"),
                        Line::from(" release/               Site policy and store listing"),
                        Line::from(" test/project.test.mjs  Starter checks"),
                    ]);
                } else {
                    let (stem, ui) = starter_names::names(example);
                    rows.extend([
                        Line::from(format!(" services/{stem}.{module}    Wasm module source")),
                        Line::from(format!(" ui/{ui}.tsx    React interface")),
                        Line::from(" ui/style.css           Colors and layout"),
                        Line::from(" psibase.json           Site settings"),
                        Line::from(" appstore/              Listing and artwork"),
                        Line::from(" tests/ui.json          Browser checks"),
                    ]);
                }
                rows.extend([
                    Line::from(" pside.json             Project settings"),
                    Line::from(" pside.lock             SDK digest"),
                ]);
            } else {
                rows.extend([
                    Line::from(" The ZIP contains an editable source folder with a locked SDK."),
                    Line::from(" Open the extracted folder in PsiDE to edit and build."),
                    Line::from(" Saving here creates no account and submits no transaction."),
                    Line::from(""),
                    Line::styled(" From the command line", title),
                    Line::from(format!(
                        " clpsi pside new {example} --template {template} -o {example}.zip"
                    )),
                ]);
            }
            frame.render_widget(
                Paragraph::new(rows).wrap(Wrap { trim: false }),
                frame.area(),
            );
        });
    });
    let hint = if with(|w| w.output.is_some()) {
        "↑↓ scroll   Esc project"
    } else {
        "↑↓ template   Enter save   Tab files   ? commands   Esc clear or close"
    };
    term::client().hint(hint.into());
}

async fn command(method: &str, body: Vec<u8>) -> Result<Vec<String>> {
    // Choosing a folder or saving the ZIP can wait for the user.
    let bytes = Remote::new("pside")
        .timeout(0)
        .call_raw(method, body)
        .await?;
    let progress: Progress = psio::from_pssz(&bytes)
        .map_err(|_| Error::new("PsiDE returned an unreadable command result."))?;
    if !progress.done {
        return Err(Error::new("This plugin requires an updated terminal view."));
    }
    Ok(progress.lines)
}

struct View;
impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        with(|w| match w.screen.as_mut() {
            Some(screen) => screen.resize(cols, rows),
            None => w.screen = Some(Screen::new(cols, rows)),
        });
        draw();
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        draw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        if with(|w| w.saving) {
            return Ok(());
        }
        let selected = match key.code.as_str() {
            "F1" | "?" => Some(("Commands", "cmd_help")),
            "F2" => Some(("Project audit", "cmd_audit")),
            "F3" => Some(("Local dependencies", "cmd_deps")),
            "F4" => Some(("SDK pins", "cmd_sdk")),
            "F5" => Some(("Tickets tests", "cmd_test")),
            _ => None,
        };
        if let Some((title, method)) = selected {
            with(|w| {
                w.saving = true;
                w.output = Some((title, vec!["Waiting for PsiDE…".into()]));
                w.scroll = 0;
            });
            draw();
            let args = if method == "cmd_test" {
                psio::to_pssz(&("tickets".to_string(), None::<String>))
            } else {
                psio::to_pssz(&())
            };
            let lines = command(method, args)
                .await
                .unwrap_or_else(|err| vec![err.text().to_string()]);
            with(|w| {
                w.saving = false;
                w.output = Some((title, lines));
            });
            draw();
            return Ok(());
        }
        let request = with(|w| {
            if w.output.is_some() {
                match key.code.as_str() {
                    "Esc" => w.output = None,
                    "Down" => w.scroll = w.scroll.saturating_add(1),
                    "PageDown" => w.scroll = w.scroll.saturating_add(10),
                    "Up" => w.scroll = w.scroll.saturating_sub(1),
                    "PageUp" => w.scroll = w.scroll.saturating_sub(10),
                    _ => {}
                }
                return None;
            }
            match key.code.as_str() {
                "Down" | "Right" => {
                    w.selected = (w.selected + 1) % STARTERS.len();
                    w.notice.clear();
                }
                "Up" | "Left" => {
                    w.selected = (w.selected + STARTERS.len() - 1) % STARTERS.len();
                    w.notice.clear();
                }
                "Esc" if w.details => w.details = false,
                "Esc" if w.name.is_empty() => term::client().quit(),
                "Esc" => { w.name.clear(); w.notice.clear(); }
                "Tab" => w.details = !w.details,
                "Backspace" => { w.name.pop(); w.notice.clear(); }
                "Enter" if envelope::valid_app(&w.name) => {
                    w.saving = true;
                    w.notice = "Choose where to save the project.".into();
                    return Some((w.name.clone(), STARTERS[w.selected].0));
                }
                "Enter" => w.notice = "Use 1–24 lowercase letters, digits or single hyphens. Start with a letter, avoid x- and end with a letter or digit.".into(),
                c if !key.alt && !key.ctrl && c.len() == 1 => {
                    if w.name.len() >= 24 {
                        w.notice = "App names have at most 24 characters.".into();
                    } else if c.as_bytes()[0].is_ascii_lowercase() || c.as_bytes()[0].is_ascii_digit() || c == "-" {
                        w.name.push_str(c);
                        w.notice.clear();
                    } else {
                        w.notice = "Use lowercase letters, digits or single hyphens.".into();
                    }
                }
                _ => {}
            }
            None
        });
        draw();
        if let Some((name, template)) = request {
            let notice = command(
                "cmd_new",
                psio::to_pssz(&(name, Some(template.to_string()))),
            )
            .await
            .map(|lines| lines.join(" "))
            .unwrap_or_else(|err| err.text().to_string());
            with(|w| {
                w.saving = false;
                w.notice = notice;
            });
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
