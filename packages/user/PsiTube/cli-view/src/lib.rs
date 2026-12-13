//! PsiTube on a terminal: `psitube`'s `/cli/cli.wasm`.
//!
//! The RECORDS of videos, read by the app's own plugin: the latest of
//! every channel, or the signed-in account's own channel. A terminal
//! plays no video; it says what a video is, where its blocks are kept,
//! who may watch and WHO PAYS THE HOST for watching, in the same words
//! as the page. Sharing between viewers is a thing of the page (a
//! browser's WebRTC): a terminal takes every block from the host, and
//! says so.

use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Remote, Result};
use psitube_client_api::{self as api, Video, LIST, PUBLIC, SIGNED_IN};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Wrap};
use std::cell::RefCell;

pub const HINT: &str = "↑↓: choose   Tab: latest / your channel   n: older   r: read again   Esc: leave";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum List {
    #[default]
    Latest,
    Mine,
}

/// What the screen is drawn from.
#[derive(Default)]
pub struct Model {
    pub list: List,
    /// None: not read yet.
    pub videos: Option<Vec<Video>>,
    /// Where an older page starts; 0: there is none.
    pub next: u64,
    pub chosen: usize,
    /// Why it could not be read, in the plugin's words.
    pub failed: Option<String>,
}

/// A time in seconds since 1970 as a day, UTC: "2033-05-18".
pub fn day(seconds: u32) -> String {
    // (Days to a civil date: the usual arithmetic on eras of 400 years.)
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// A length as a clock: "1:02:03", "4:05".
pub fn clock(ms: u32) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A size in the units a host prices: "7.5 MB", "1.20 GB".
pub fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} KB", bytes.div_ceil(1000))
    }
}

/// WHO MAY WATCH AND WHO PAYS THE HOST, for the account `me` looking at
/// `video`: the page's own sentences. THE HOST'S RULE (`wire::read::pays`):
/// whoever is signed in pays for what they read, at every level; the owner
/// pays only for a public video read by somebody who is not signed in
/// (`me` empty).
pub fn who_pays(video: &Video, me: &str) -> &'static str {
    if video.read == PUBLIC && me.is_empty() {
        return "Anyone can watch this. The channel pays the host for what you watch.";
    }
    match (video.read, video.owner == me) {
        (PUBLIC, true) => "Anyone can watch this. You pay the host for views by people who are not signed in.",
        (PUBLIC, false) => "Anyone can watch this. You pay the host for what you watch from it.",
        (SIGNED_IN, true) => "Anyone signed in can watch. Each viewer pays the host for what they take from it.",
        (SIGNED_IN, false) => "You pay the host for what you watch from it.",
        (LIST, true) => "Only the accounts you listed at the host can watch. Each pays the host for what they take.",
        _ => "Only listed accounts can watch.",
    }
}

/// The screen, as text; `me`: the signed-in account.
pub fn lines(m: &Model, me: &str) -> Vec<String> {
    let mut out = vec![
        match m.list {
            List::Latest => "PsiTube: the latest videos".to_string(),
            List::Mine => "PsiTube: your channel".to_string(),
        },
        String::new(),
    ];
    if let Some(why) = &m.failed {
        out.push(format!("  It could not be read: {why}"));
        return out;
    }
    let Some(videos) = &m.videos else {
        out.push("  Reading…".to_string());
        return out;
    };
    if videos.is_empty() {
        out.push(match m.list {
            List::Latest => "  No videos yet.".to_string(),
            List::Mine => "  You have published no video. Publishing is done in the PsiTube page.".to_string(),
        });
        return out;
    }
    for (i, video) in videos.iter().enumerate() {
        out.push(format!(
            "{} {:<40.40} {:>8}  {:<18} {}",
            if i == m.chosen { ">" } else { " " },
            video.title,
            clock(video.duration_ms),
            video.owner,
            day(video.published)
        ));
    }
    if m.next != 0 {
        out.push("  (n: older videos)".to_string());
    }
    if let Some(video) = videos.get(m.chosen) {
        out.push(String::new());
        out.push(format!("{}  ({} by {}, {}x{}, {})", video.title, clock(video.duration_ms), video.owner, video.width, video.height, size(video.bytes)));
        out.push(format!("  Kept at: {} (as the channel said it; checked against the registry before it is reached)", video.hosts.join(", ")));
        out.push(format!("  {}", who_pays(video, me)));
        out.push("  A terminal plays no video. In the page, with \"Share video with other viewers\" on, segments".to_string());
        out.push("  come from other viewers and are not charged by the host; it is off until you turn it on.".to_string());
    }
    out
}

struct State {
    screen: Option<Screen>,
    model: Model,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State { screen: None, model: Model::default() });
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn redraw() {
    let me = host::user();
    with(|s| {
        let Some(mut screen) = s.screen.take() else {
            return;
        };
        let chosen = s.model.chosen + 2;
        let text: Vec<Line> = lines(&s.model, &me)
            .into_iter()
            .enumerate()
            .map(|(i, line)| match i {
                0 => Line::styled(line, Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                i if i == chosen && s.model.videos.as_ref().is_some_and(|v| !v.is_empty()) => Line::styled(line, Style::new().add_modifier(Modifier::BOLD)),
                _ => Line::from(line),
            })
            .collect();
        screen.draw(|frame| frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), frame.area()));
        s.screen = Some(screen);
    });
}

/// Reads the list from `before` (0: the newest).
async fn load(before: u64) {
    let list = with(|s| s.model.list);
    let answer = match list {
        List::Latest => plugin().latest(before).await,
        List::Mine => plugin().channel(String::new(), before).await,
    };
    with(|s| match answer {
        Ok(page) => {
            s.model.failed = None;
            s.model.videos = Some(page.videos);
            s.model.next = page.next;
            s.model.chosen = 0;
        }
        Err(error) => s.model.failed = Some(error.text().to_string()),
    });
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|s| match &mut s.screen {
            Some(screen) => {
                screen.resize(cols, rows);
                false
            }
            None => {
                s.screen = Some(Screen::new(cols, rows));
                true
            }
        });
        redraw();
        if first {
            term::client().hint(HINT.to_string());
            load(0).await;
            redraw();
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        match key.code.as_str() {
            "Esc" => term::client().quit(),
            "Up" => with(|s| s.model.chosen = s.model.chosen.saturating_sub(1)),
            "Down" => with(|s| {
                let most = s.model.videos.as_ref().map_or(0, |v| v.len().saturating_sub(1));
                s.model.chosen = (s.model.chosen + 1).min(most);
            }),
            "Tab" => {
                with(|s| {
                    let list = if s.model.list == List::Latest { List::Mine } else { List::Latest };
                    s.model = Model { list, ..Model::default() };
                });
                redraw();
                load(0).await;
            }
            "n" if !key.ctrl => {
                let next = with(|s| s.model.next);
                if next != 0 {
                    load(next).await;
                }
            }
            "r" if !key.ctrl => {
                with(|s| s.model = Model { list: s.model.list, ..Model::default() });
                redraw();
                load(0).await;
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
        // The client's messages only: the plugin emits no events.
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            Ok(Vec::new())
        }
    },
}
