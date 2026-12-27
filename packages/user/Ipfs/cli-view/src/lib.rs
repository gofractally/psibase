//! Files on a terminal: `ipfs`'s `/cli/cli.wasm`.
//!
//! A file manager over the app's client plugin: one folder of an
//! account's files, moved through with the keys; and, for the user's own
//! files, what changes them. The view holds no logic and no file: it
//! asks its plugin and draws what the plugin says, and reads again when
//! the plugin says something changed. A file of this computer is chosen
//! in the CLIENT's own chooser (the plugin asks the host for it; this
//! view never sees a path), and is read and sent by the plugin, a piece
//! for each `work` this view asks for.
//!
//! The words are the web page's (`../ui/MOCK.md`): files, folder, site,
//! upload, download, unpin, storage, refund.

use ipfs_client_api::{
    self as api, events::ApiHandler as EventsHandler, local,
    local::events::ApiHandler as LocalEventsHandler,
};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Page, Remote, Result, Watcher};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// How many entries of a folder are asked for at a time.
const PAGE: u32 = 100;

#[derive(Clone, PartialEq)]
enum Ask {
    NewFolder,
    Rename(String),
    Move(String),
    Copy(String),
    Account,
    /// Publish a folder of this computer as a folder here.
    Publish,
}

enum Dialog {
    /// One line typed: what for, and the text.
    Input(Ask, String),
    /// Before an upload: what was chosen, and what it will cost.
    Cost {
        to: String,
        as_folder: bool,
        chosen: Vec<local::Chosen>,
        tier: u8,
        cost: Option<local::Estimate>,
        asked: bool,
    },
    /// Before an unpin: what comes back.
    Unpin {
        name: String,
        path: String,
        folder: bool,
        cost: api::Cost,
    },
    Link {
        link: String,
        by_content: String,
    },
    /// The apps that keep files for the user (`ipfs.apps`), and which one the arrow is on.
    Apps {
        folders: Vec<api::apps::AppFolder>,
        at: usize,
    },
}

struct Kept {
    name: String,
    written: u64,
    size: u64,
    error: String,
}

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    user: String,
    network: String,
    /// Nobody is signed in and no account's files are open.
    landing: bool,
    opened: api::Opened,
    entries: Vec<api::Entry>,
    more: bool,
    end: String,
    selected: usize,
    uploads: Vec<api::Upload>,
    /// The names of the files chosen here, by their upload.
    names: BTreeMap<String, String>,
    kept: Vec<Kept>,
    /// The uploads strip has the keys, and which upload.
    strip: Option<usize>,
    dialog: Option<Dialog>,
    message: String,
    failed: bool,
    working: bool,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book::default());
    static FOLDER: Watcher = Watcher::new();
    static UPLOADS: Watcher = Watcher::new();
}

fn with<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with(|b| f(&mut b.borrow_mut()))
}

fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()))
}

fn apps() -> api::apps::api::Proxy<Remote> {
    api::apps::api::Proxy(Remote::to(host::service()))
}

fn device() -> local::api::Proxy<Remote> {
    local::api::Proxy(Remote::to(host::service()))
}

const HINT_MINE: &str = "↑↓ Enter open  ← up  n new folder  u upload  p publish a folder  d download  r rename  m move  c copy  x unpin  l link  g account  a apps  Tab uploads";
/// In a folder of the user's own website whose address does not show what is kept.
const HINT_SITE: &str = "w publish the website  ↑↓ Enter open  ← up  n new folder  u upload  p publish a folder  d download  r rename  m move  c copy  x unpin  l link  g account  a apps  Tab uploads";
const HINT_THEIRS: &str =
    "↑↓ Enter open  ← up  d download  l link  g another account's files  Esc back";
const HINT_LANDING: &str = "s sign in   g look at an account's files   Esc leave";
const HINT_UNREAD: &str = "r read again   g look at an account's files   Esc leave";
const HINT_INPUT: &str = "Enter: do it   Esc: cancel";
const HINT_COST: &str =
    "Enter upload   t keep them for pages and apps / for contracts   Esc cancel";
const HINT_UNPIN: &str = "u unpin   Esc keep";
const HINT_LINK: &str = "Esc close (select the link with the terminal to copy it)";
const HINT_APPS: &str = "↑↓ an app   x stop it (its files stay)   a allow it again   Esc close";
const HINT_STRIP: &str = "↑↓ an upload   Enter continue   x cancel   Tab or Esc back to the files";

pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A file's type as a person says it, from what its name ends in.
fn kind_word(content_type: &str) -> String {
    let word = match content_type {
        "text/html" => "web page",
        "text/css" => "style sheet",
        "application/pdf" => "document",
        "application/json" => "data",
        "application/wasm" => "program",
        "" | "application/octet-stream" => "file",
        other if other.contains("javascript") => "script",
        other if other.starts_with("image/") => "picture",
        other if other.starts_with("video/") => "video",
        other if other.starts_with("audio/") => "sound",
        other if other.starts_with("text/") => "text",
        other => other,
    };
    word.to_string()
}

fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// "Link": a file's or a folder's address by its name, at the Files
/// origin. Each name of the path is written as an address has it
/// (`ipfs_core::in_address`, the page's rule: `ui/src/lib/words.ts`): a
/// name with `#`, `?`, `%` or a space written as it is makes an address a
/// browser cuts or misreads. THE ACCOUNT TOO: the text of an account whose
/// name is hashed is `#` and 13 characters (gofractally/psibase#2718), and
/// `/@#…` is the path `/@` and a fragment.
fn link_by_name(network: &str, account: &str, path: &str, folder: bool) -> String {
    let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
    format!(
        "https://ipfs.{network}/@{}{}{}",
        ipfs_core::in_address(account),
        ipfs_core::path_in_address(&names),
        if folder { "/" } else { "" }
    )
}

fn parent(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".to_string(),
        Some((above, _)) => above.to_string(),
    }
}

/// The estimated cost or refund, where the plugin gave one that can be
/// shown. It is an estimate and is worded as one: the network settles a
/// transaction at the price of storage when it is applied, and what
/// others store and free before then moves that price.
fn price(cost: &api::Cost, least: bool) -> String {
    let about = if least { "at least " } else { "about " };
    match (cost.billed, cost.amount.is_empty()) {
        (false, _) => "nothing: this network does not charge for storage".to_string(),
        (true, true) => "not available yet".to_string(),
        (true, false) => format!("{about}{} (the billing token's smallest unit)", cost.amount),
    }
}

fn bar(done: u64, of: u64) -> String {
    let filled = if of == 0 {
        15
    } else {
        (done.min(of) * 15 / of) as usize
    };
    format!("{}{}", "▮".repeat(filled), "▯".repeat(15 - filled))
}

fn hint_now(b: &Book) -> &'static str {
    match (&b.dialog, b.strip) {
        (Some(Dialog::Input(..)), _) => HINT_INPUT,
        (Some(Dialog::Cost { .. }), _) => HINT_COST,
        (Some(Dialog::Unpin { .. }), _) => HINT_UNPIN,
        (Some(Dialog::Link { .. }), _) => HINT_LINK,
        (Some(Dialog::Apps { .. }), _) => HINT_APPS,
        (None, Some(_)) => HINT_STRIP,
        (None, None) if b.landing => HINT_LANDING,
        (None, None) if b.opened.account.is_empty() => HINT_UNREAD,
        (None, None) if can_publish(&b.opened) => HINT_SITE,
        (None, None) if b.opened.mine => HINT_MINE,
        (None, None) => HINT_THEIRS,
    }
}

/// What an account's address shows, against what is kept at `site`: the
/// web page's three states (`../ui/MOCK.md`, "The banner's three states"),
/// from the two ids the plugin reads apart with every folder of the site.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SiteState {
    /// Nothing is published: the address shows no pages.
    None,
    /// The address shows the folder that is kept.
    Same,
    /// The address shows what was published before, not what is kept now.
    Differs,
}

fn site_state(o: &api::Opened) -> SiteState {
    if o.site_shown.is_empty() {
        SiteState::None
    } else if o.site_shown == o.site_kept {
        SiteState::Same
    } else {
        SiteState::Differs
    }
}

/// Publishing is offered: a folder of the user's own website is open, and
/// its address does not show what is kept there.
fn can_publish(o: &api::Opened) -> bool {
    o.mine && o.found && o.site && !o.site_kept.is_empty() && site_state(o) != SiteState::Same
}

/// What is said of a publish that did not happen. Another app's question
/// that was not answered: its sentence alone (neither the app nor the
/// request's id, which travel in front of it), and how to be asked again.
/// Anything else: the failure's own words.
fn not_published(error: &pcp::Error) -> String {
    match (error.needed(), error.text().split_once(": ")) {
        (Some(_), Some((_, sentence))) => {
            format!("Not published: the question “{sentence}” was not answered. w asks again.")
        }
        _ => error.text().to_string(),
    }
}

/// The uploads that are shown: those that are not in their folder yet.
fn in_progress(b: &Book) -> Vec<&api::Upload> {
    b.uploads
        .iter()
        .filter(|upload| upload.state != api::state::DONE)
        .collect()
}

fn upload_name(b: &Book, upload: &api::Upload) -> String {
    match b.names.get(&upload.id) {
        Some(name) => name.clone(),
        None if upload.path.is_empty() => "(a file of a folder)".to_string(),
        None => upload
            .path
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string(),
    }
}

fn popup(frame: &mut ratatui::Frame, area: Rect, width: u16, height: u16, title: &str) -> Rect {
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
        .title(format!(" {title} "))
        .border_style(Style::new().fg(Color::Cyan));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    inner
}

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        screen.draw(|frame| draw(frame, b));
        b.screen = Some(screen);
    });
    term::client().hint(with(|b| hint_now(b)).to_string());
}

fn draw(frame: &mut ratatui::Frame, b: &Book) {
    let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let green = Style::new().fg(Color::Green);
    let area = frame.area();
    let status = Line::styled(
        format!("  {}", b.message),
        Style::new().fg(if b.failed {
            Color::LightRed
        } else {
            Color::Green
        }),
    );
    if b.landing {
        let lines = vec![
            Line::styled("Files", head),
            Line::from(""),
            Line::from("  Keep files and a website on the network."),
            Line::from(""),
            Line::styled("  s   Sign in, to see your files", bold),
            Line::styled("  g   Look at an account's files", bold),
            Line::from(""),
            status,
        ];
        for (line, key) in [(4u16, "s"), (5u16, "g")] {
            term::hit(Rect::new(area.x, area.y + line, area.width, 1), key);
        }
        frame.render_widget(Paragraph::new(lines), area);
        draw_dialog(frame, b, area);
        return;
    }
    let o = &b.opened;
    if o.account.is_empty() {
        // Nothing could be read (the network did not answer): said, with the way on.
        let lines = vec![Line::styled("Files", head), Line::from(""), Line::from("  Your files could not be read.   r: read again   g: an account's files   Esc: leave"), Line::from(""), status];
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        draw_dialog(frame, b, area);
        return;
    }
    let whose = if o.mine {
        "Your files".to_string()
    } else {
        format!("{}'s files", o.account)
    };
    let mut path_line = whose.clone();
    for name in o.path.split('/').filter(|name| !name.is_empty()) {
        path_line.push_str("  /  ");
        path_line.push_str(name);
    }
    let mut lines = vec![Line::styled(path_line, head)];
    let site_of = if o.mine {
        "your".to_string()
    } else {
        format!("{}'s", o.account)
    };
    // Where the website's files are KEPT, then what its address SHOWS, which
    // is what was published and is read apart from the path.
    lines.push(match (o.found, o.site) {
        (true, true) => {
            let address = format!("{}.{}", o.account, b.network);
            let (mark, shown, style) = match site_state(o) {
                SiteState::Same => (
                    '●',
                    format!("Published: {address} shows these files."),
                    green,
                ),
                SiteState::None => (
                    '○',
                    format!("Nothing is published: {address} shows no pages."),
                    Style::new().fg(Color::Yellow),
                ),
                SiteState::Differs => (
                    '○',
                    format!(
                        "Not published as it is now: {address} shows what was published before."
                    ),
                    Style::new().fg(Color::Yellow),
                ),
            };
            Line::styled(
                format!("  {mark} Files of {site_of} website. {shown}"),
                style,
            )
        }
        _ => Line::from(""),
    });
    let width = area.width as usize;
    let name_room = width.saturating_sub(64).clamp(12, 44);
    let cut = |text: &str, room: usize| -> String {
        if text.chars().count() > room {
            text.chars()
                .take(room.saturating_sub(1))
                .chain(std::iter::once('…'))
                .collect()
        } else {
            text.to_string()
        }
    };
    // The uploads and what is being kept, at the foot; then the message.
    let progress = in_progress(b);
    let foot = if progress.is_empty() && b.kept.is_empty() {
        0
    } else {
        1 + progress.len().min(4) + b.kept.len().min(2)
    };
    let room = (area.height as usize)
        .saturating_sub(lines.len() + 1 + foot + 2)
        .max(1);
    if !o.found {
        let name = o.path.rsplit('/').next().unwrap_or_default();
        lines.push(Line::from(""));
        lines.push(Line::from(match (o.path.as_str(), o.mine) {
            ("/", true) => {
                "  You have no files yet.  u: upload files   n: make a folder".to_string()
            }
            ("/", false) => format!("  {} has no files.", o.account),
            (_, true) => format!("  You have nothing named \"{name}\" here.   ← goes up"),
            (_, false) => format!(
                "  {} has nothing named \"{name}\" here.   ← goes up",
                o.account
            ),
        }));
    } else {
        lines.push(Line::styled(
            format!("    {:<name_room$} {:>10}   {}", "Name", "Size", "Type"),
            dim,
        ));
        if b.entries.is_empty() {
            lines.push(Line::styled(
                if o.mine {
                    "    Nothing here yet.  u: upload files   n: make a folder"
                } else {
                    "    Nothing here."
                },
                dim,
            ));
        }
        let top = b.selected.saturating_sub(room.saturating_sub(1));
        for (i, entry) in b.entries.iter().enumerate().skip(top).take(room) {
            let folder = entry.kind == "folder";
            let mark = if i == b.selected && b.strip.is_none() {
                "▸"
            } else {
                " "
            };
            let name = if folder {
                format!("▸ {}", entry.name)
            } else {
                format!("  {}", entry.name)
            };
            // (Of a file stored compressed the size is the stored one, and the row says so.)
            let kind = if folder {
                "folder".to_string()
            } else if entry.encoding == "br" {
                format!("{}, stored compressed", kind_word(&entry.content_type))
            } else {
                kind_word(&entry.content_type)
            };
            // The top folder `site` is where the files of the account's website are
            // kept, and its address is where they are shown once published. (What is
            // published is not read here.)
            let site = if folder && o.path == "/" && entry.name == "site" {
                format!("   ● files of {}.{}", o.account, b.network)
            } else {
                String::new()
            };
            let text = format!(
                "{mark} {:<w$} {:>10}   {kind}{site}",
                cut(&name, name_room + 2),
                human(entry.size),
                w = name_room + 2
            );
            let style = if i == b.selected && b.strip.is_none() {
                bold
            } else {
                Style::new()
            };
            term::hit(
                Rect::new(area.x, area.y + lines.len() as u16, area.width, 1),
                format!("row:{i}"),
            );
            lines.push(Line::styled(text, style));
        }
        if b.more || b.entries.len() > top + room {
            lines.push(Line::styled(
                if b.more {
                    "    and more: ↓ at the end reads on"
                } else {
                    "    …"
                },
                dim,
            ));
        }
    }
    while lines.len() + foot + 1 < area.height as usize {
        lines.push(Line::from(""));
    }
    if foot > 0 {
        let count = progress.len();
        lines.push(Line::styled(
            match count {
                0 => "Keeping on this computer".to_string(),
                1 => "Uploading 1 file".to_string(),
                n => format!("Uploading {n} files"),
            },
            head,
        ));
        let first = b.strip.unwrap_or(0).saturating_sub(3);
        for (i, upload) in progress.iter().enumerate().skip(first).take(4) {
            let mark = if b.strip == Some(i) { "▸" } else { " " };
            let name = cut(&upload_name(b, upload), 28);
            let text = if !upload.error.is_empty() {
                format!(
                    "{mark} {name:<28} Could not finish: {}   [Enter continue] [x cancel]",
                    upload.error
                )
            } else if upload.state == api::state::HASHING {
                format!(
                    "{mark} {name:<28} reading  {} of {}",
                    human(upload.hashed),
                    human(upload.size)
                )
            } else if upload.state == api::state::READY {
                match upload.encoding.as_str() {
                    "br" => format!(
                        "{mark} {name:<28} ready  {}, compressed to {}",
                        human(upload.size),
                        human(upload.stored_size)
                    ),
                    _ => format!("{mark} {name:<28} ready  {}", human(upload.size)),
                }
            } else {
                // (What is sent and stored: of a file stored compressed, its compressed bytes.)
                format!(
                    "{mark} {name:<28} {}  {} of {}",
                    bar(upload.stored, upload.stored_size),
                    human(upload.stored),
                    human(upload.stored_size)
                )
            };
            let style = if !upload.error.is_empty() {
                Style::new().fg(Color::LightRed)
            } else {
                Style::new()
            };
            term::hit(
                Rect::new(area.x, area.y + lines.len() as u16, area.width, 1),
                format!("upload:{i}"),
            );
            lines.push(Line::styled(cut(&text, width), style));
        }
        for kept in b.kept.iter().rev().take(2) {
            let name = cut(&kept.name, 28);
            lines.push(Line::from(if !kept.error.is_empty() {
                format!("  {name:<28} Could not be kept: {}", kept.error)
            } else if kept.written >= kept.size {
                format!("  {name:<28} kept on this computer  {}", human(kept.size))
            } else {
                format!(
                    "  {name:<28} {}  {} of {}  (download)",
                    bar(kept.written, kept.size),
                    human(kept.written),
                    human(kept.size)
                )
            }));
        }
    }
    lines.push(status);
    frame.render_widget(Paragraph::new(lines), area);
    draw_dialog(frame, b, area);
}

fn draw_dialog(frame: &mut ratatui::Frame, b: &Book, area: Rect) {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let dim = Style::new().fg(Color::DarkGray);
    match &b.dialog {
        None => {}
        Some(Dialog::Input(ask, text)) => {
            let (title, label) = match ask {
                Ask::NewFolder => ("New folder".to_string(), "Name"),
                Ask::Rename(name) => (format!("Rename \"{name}\""), "New name"),
                Ask::Move(name) => (format!("Move \"{name}\" to…"), "Folder"),
                Ask::Copy(name) => (format!("Make a copy of \"{name}\""), "Name of the copy"),
                Ask::Account => ("Look at an account's files".to_string(), "Account"),
                Ask::Publish => (
                    "Publish a folder of this computer".to_string(),
                    "As the folder",
                ),
            };
            let inner = popup(
                frame,
                area,
                78,
                if *ask == Ask::Publish { 7 } else { 5 },
                &title,
            );
            let mut lines = vec![Line::from(""), Line::from(format!(" {label}:  {text}"))];
            if *ask == Ask::Publish {
                lines.push(Line::from(""));
                lines.push(Line::styled(
                    " You choose the folder next. It takes this folder's place in one step.",
                    dim,
                ));
            }
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
            frame.set_cursor_position((
                inner.x + 1 + label.chars().count() as u16 + 3 + text.chars().count() as u16,
                inner.y + 1,
            ));
        }
        Some(Dialog::Cost {
            to,
            as_folder,
            chosen,
            tier,
            cost,
            ..
        }) => {
            let folder = if to == "/" {
                "your files".to_string()
            } else {
                format!("\"{}\"", to.rsplit('/').next().unwrap_or_default())
            };
            let count = chosen.len();
            let files = if count == 1 {
                "1 file".to_string()
            } else {
                format!("{count} files")
            };
            let title = if *as_folder {
                format!("Publish {files} as {folder}")
            } else {
                format!("Add {files} to {folder}")
            };
            let shown = 6usize;
            let height = 12 + chosen.len().min(shown) as u16 + u16::from(chosen.len() > shown);
            let inner = popup(frame, area, 88, height, &title);
            let mut lines = vec![Line::from("")];
            for file in chosen.iter().take(shown) {
                let state = b.uploads.iter().find(|upload| upload.id == file.upload);
                let note = match state {
                    Some(upload) if !upload.error.is_empty() => {
                        format!("could not be read: {}", upload.error)
                    }
                    Some(upload) if upload.state == api::state::HASHING => {
                        format!("reading {}", human(upload.hashed))
                    }
                    _ if file.replaces => "replaces the one there".to_string(),
                    _ => String::new(),
                };
                lines.push(Line::from(format!(
                    "   {:<30} {:>10}   {note}",
                    file.name.chars().take(30).collect::<String>(),
                    human(file.size)
                )));
            }
            if chosen.len() > shown {
                lines.push(Line::styled(
                    format!("   and {} more", chosen.len() - shown),
                    dim,
                ));
            }
            lines.push(Line::from(""));
            let (pages, contracts) = if *tier == api::tier::REPLICATED {
                ("(•)", "( )")
            } else {
                ("( )", "(•)")
            };
            lines.push(Line::from(format!(" Keep them:  {pages} for pages and apps    {contracts} for contracts   (t changes it)")));
            lines.push(Line::from(""));
            match cost {
                None => lines.push(Line::styled(
                    " Reading the files, to know what the network already has…",
                    dim,
                )),
                Some(estimate) => {
                    lines.push(Line::from(format!(
                        " Already stored on the network:   {:>10}  (not sent)",
                        human(estimate.present)
                    )));
                    lines.push(Line::from(format!(
                        " New storage:                     {:>10}",
                        human(estimate.cost.bytes)
                    )));
                    lines.push(Line::from(format!(
                        " Estimated cost:                  {}",
                        price(&estimate.cost, false)
                    )));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::styled(" Unpinning later returns the storage to your reserved disk. No tokens are paid for it.", dim));
            lines.push(Line::styled(
                if cost.is_some() {
                    " Enter: upload      Esc: cancel"
                } else {
                    " Esc: cancel"
                },
                bold,
            ));
            term::hit(
                Rect::new(inner.x, inner.y + lines.len() as u16 - 1, 16, 1),
                "Enter",
            );
            term::hit(
                Rect::new(inner.x + 16, inner.y + lines.len() as u16 - 1, 20, 1),
                "Esc",
            );
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }
        Some(Dialog::Unpin {
            name, folder, cost, ..
        }) => {
            let inner = popup(frame, area, 78, 12, &format!("Unpin \"{name}\"?"));
            let least = if cost.complete { "" } else { "at least " };
            let mut lines = vec![
                Line::from(""),
                Line::from(if *folder {
                    " The folder and everything in it leave your files."
                } else {
                    " The file leaves your files."
                }),
                Line::from(" Files that nobody else keeps are removed from the network."),
                Line::from(""),
                Line::from(format!(" Storage released:   {least}{}", human(cost.bytes))),
                Line::from(if cost.billed {
                    " It returns to your reserved disk. No tokens are paid for it."
                } else {
                    " This network does not charge for storage."
                }),
            ];
            if cost.billed {
                lines.push(Line::styled(
                    " Reserved disk is used before any is bought.",
                    dim,
                ));
            } else {
                lines.push(Line::from(""));
            }
            lines.push(Line::from(""));
            lines.push(Line::styled(" u: unpin      Esc: keep", bold));
            term::hit(Rect::new(inner.x, inner.y + 8, 12, 1), "u");
            term::hit(Rect::new(inner.x + 12, inner.y + 8, 14, 1), "Esc");
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }
        Some(Dialog::Link { link, by_content }) => {
            let inner = popup(
                frame,
                area,
                area.width.saturating_sub(4).min(110),
                9,
                "Link",
            );
            let lines = vec![
                Line::from(""),
                Line::from(format!(" {link}")),
                Line::from(""),
                Line::styled(" By content (the same bytes, wherever they are):", dim),
                Line::from(format!(" {by_content}")),
            ];
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }
        Some(Dialog::Apps { folders, at }) => {
            let inner = popup(
                frame,
                area,
                78,
                (folders.len() as u16).max(1) + 4,
                "Apps that keep files for you",
            );
            let mut lines = vec![Line::from("")];
            if folders.is_empty() {
                lines.push(Line::styled(" No app keeps files for you.", dim));
            }
            for (i, folder) in folders.iter().enumerate() {
                let state = if folder.granted {
                    format!(
                        "{} of {}{}",
                        human(folder.used),
                        human(folder.quota),
                        if folder.by_default {
                            "  (given by the network, for its settings)"
                        } else {
                            ""
                        }
                    )
                } else {
                    format!("stopped; its folder holds {}", human(folder.used))
                };
                let line = format!(
                    " {} @{:<14} {state}",
                    if i == *at { "›" } else { " " },
                    folder.app
                );
                lines.push(if i == *at {
                    Line::styled(line, bold)
                } else {
                    Line::from(line)
                });
            }
            frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        }
    }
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

/// The open folder and its first entries, read again.
async fn load() -> Result<()> {
    let watcher = FOLDER.with(Watcher::clone);
    watcher
        .run(|| async {
            let opened = plugin().folder().await?;
            let page = plugin().entries(Page::first(PAGE)).await?;
            with(|b| {
                // Folders first, as the plugin's names are in order.
                let mut entries: Vec<api::Entry> = page.edges.into_iter().map(|e| e.node).collect();
                entries.sort_by_key(|entry| entry.kind != "folder");
                b.more = page.page_info.has_next_page;
                b.end = page.page_info.end_cursor;
                b.selected = b.selected.min(entries.len().saturating_sub(1));
                b.entries = entries;
                b.opened = opened;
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

/// The uploads, read again; and, in the dialog before an upload, the
/// cost once every chosen file was read.
async fn load_uploads() {
    let watcher = UPLOADS.with(Watcher::clone);
    let read = watcher
        .run(|| async {
            let uploads = plugin().uploads(Page::first(50)).await?;
            with(|b| {
                b.uploads = uploads.edges.into_iter().map(|e| e.node).collect();
                let count = in_progress(b).len();
                b.strip = b.strip.filter(|_| count > 0).map(|at| at.min(count - 1));
            });
            Ok(())
        })
        .await;
    if let Err(error) = read {
        say(Err(error));
    }
    let ask = with(|b| {
        let ready = |id: &String| {
            b.uploads
                .iter()
                .any(|upload| upload.id == *id && upload.state == api::state::READY)
        };
        match &b.dialog {
            Some(Dialog::Cost {
                chosen,
                cost: None,
                asked: false,
                ..
            }) if chosen.iter().all(|file| ready(&file.upload)) => Some(
                chosen
                    .iter()
                    .map(|file| file.upload.clone())
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        }
    });
    if let Some(uploads) = ask {
        with(|b| {
            if let Some(Dialog::Cost { asked, .. }) = &mut b.dialog {
                *asked = true;
            }
        });
        let answer = device().estimate_chosen(uploads).await;
        with(|b| match (&mut b.dialog, answer) {
            (Some(Dialog::Cost { cost, .. }), Ok(answer)) => *cost = Some(answer),
            (Some(Dialog::Cost { asked, .. }), Err(error)) => {
                *asked = false;
                b.message = error.text().to_string();
                b.failed = true;
            }
            _ => {}
        });
    }
    redraw();
}

/// Has the plugin do what there is to do, a piece at a time, for as long
/// as it says more remains. One at a time.
async fn work() {
    if with(|b| std::mem::replace(&mut b.working, true)) {
        return;
    }
    loop {
        match device().work().await {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) => {
                say(Err(error));
                break;
            }
        }
    }
    with(|b| b.working = false);
}

async fn open(account: String, path: String) {
    match plugin().open_folder(account, path).await {
        Ok(opened) => with(|b| {
            b.landing = false;
            b.opened = opened;
            b.entries.clear();
            b.selected = 0;
            b.message.clear();
            b.failed = false;
        }),
        Err(error) => return say(Err(error)),
    }
    reload().await;
}

/// The next page of the open folder, after the last entry that is held.
async fn read_on() {
    let end = with(|b| b.end.clone());
    match plugin().entries(Page::after(PAGE, end)).await {
        Ok(page) => with(|b| {
            b.more = page.page_info.has_next_page;
            b.end = page.page_info.end_cursor;
            b.entries.extend(page.edges.into_iter().map(|e| e.node));
        }),
        Err(error) => say(Err(error)),
    }
}

fn selected() -> Option<(api::Entry, String)> {
    with(|b| {
        b.entries
            .get(b.selected)
            .map(|entry| (entry.clone(), join(&b.opened.path, &entry.name)))
    })
}

/// A change of the user's files: said while it is made, and what came of it.
async fn change(
    doing: &str,
    done: String,
    call: impl std::future::Future<Output = Result<String>>,
) {
    say(Ok(format!("{doing}…")));
    let result = call.await;
    say(result.map(|_| done));
    reload().await;
}

/// PUBLISH (the key `w`, offered in the hint where [`can_publish`]): the
/// one call of the plugin's `publish_site`, with the id the banner was
/// drawn from, which the plugin only compares with what it reads itself.
/// Nothing else in this view publishes. Where the person has to be asked,
/// the Accounts app asks, in the client. Then the folder is read again,
/// and with it what the address shows.
async fn publish_site() {
    let (kept, address) = with(|b| {
        (
            b.opened.site_kept.clone(),
            format!("{}.{}", b.opened.account, b.network),
        )
    });
    say(Ok("Publishing…".to_string()));
    match plugin().publish_site(kept).await {
        Ok(_) => say(Ok(format!("Published: {address} shows these files."))),
        Err(error) => with(|b| {
            b.message = not_published(&error);
            b.failed = true;
        }),
    }
    reload().await;
}

/// The files of this computer are chosen (in the client's chooser), and
/// the dialog before an upload is shown for them.
async fn choose(to: String, as_folder: bool) {
    let tier = api::tier::REPLICATED;
    match device().choose(to.clone(), as_folder, tier).await {
        Ok(chosen) if chosen.is_empty() => say(Ok("Nothing was chosen.".to_string())),
        Ok(chosen) => {
            with(|b| {
                for file in &chosen {
                    b.names.insert(file.upload.clone(), file.name.clone());
                }
                b.dialog = Some(Dialog::Cost {
                    to,
                    as_folder,
                    chosen,
                    tier,
                    cost: None,
                    asked: false,
                });
                b.message.clear();
                b.failed = false;
            });
            load_uploads().await;
            work().await;
        }
        Err(error) => say(Err(error)),
    }
}

async fn input_done(ask: Ask, text: String) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let here = with(|b| b.opened.path.clone());
    match ask {
        Ask::NewFolder => {
            change(
                "Making the folder",
                format!("The folder \"{text}\" is there."),
                plugin().make_folder(join(&here, &text)),
            )
            .await
        }
        Ask::Rename(name) => {
            change(
                "Renaming",
                format!("\"{name}\" is now \"{text}\"."),
                plugin().move_to(join(&here, &name), join(&here, &text)),
            )
            .await
        }
        Ask::Move(name) => {
            let to = if text.starts_with('/') {
                text.clone()
            } else {
                join(&here, &text)
            };
            change(
                "Moving",
                format!("\"{name}\" is in {to} now."),
                plugin().move_to(join(&here, &name), join(&to, &name)),
            )
            .await
        }
        Ask::Copy(name) => {
            change(
                "Making a copy",
                format!("\"{text}\" is a copy of \"{name}\"."),
                plugin().copy_to(join(&here, &name), join(&here, &text)),
            )
            .await
        }
        Ask::Account => open(text.trim_start_matches('@').to_string(), "/".to_string()).await,
        Ask::Publish => choose(join(&here, &text), true).await,
    }
}

async fn dialog_key(key: &Key) {
    let code = key.code.as_str();
    enum Do {
        Nothing,
        Input(Ask, String),
        Upload(Vec<String>),
        Cancel(Vec<String>),
        Tier(Vec<String>, u8),
        Unpin(String, String),
        /// End an app's grant; or give it one again, of this many bytes.
        AppEnd(String),
        AppAllow(String, u64),
    }
    let act = with(|b| {
        let Some(dialog) = &mut b.dialog else {
            return Do::Nothing;
        };
        match dialog {
            Dialog::Input(ask, text) => match code {
                "Esc" => b.dialog = None,
                "Enter" => {
                    let done = Do::Input(ask.clone(), text.clone());
                    b.dialog = None;
                    return done;
                }
                "Backspace" => {
                    text.pop();
                }
                c if c.chars().count() == 1 && !key.ctrl => text.push_str(c),
                _ => {}
            },
            Dialog::Cost {
                chosen,
                tier,
                cost,
                asked,
                ..
            } => {
                let uploads: Vec<String> = chosen.iter().map(|file| file.upload.clone()).collect();
                match code {
                    "Esc" => {
                        b.dialog = None;
                        return Do::Cancel(uploads);
                    }
                    "Enter" | "u" if cost.is_some() => {
                        b.dialog = None;
                        return Do::Upload(uploads);
                    }
                    "t" => {
                        *tier = if *tier == api::tier::REPLICATED {
                            api::tier::OBJECTIVE
                        } else {
                            api::tier::REPLICATED
                        };
                        *cost = None;
                        *asked = false;
                        return Do::Tier(uploads, *tier);
                    }
                    _ => {}
                }
            }
            Dialog::Unpin { name, path, .. } => match code {
                "u" | "y" => {
                    let done = Do::Unpin(name.clone(), path.clone());
                    b.dialog = None;
                    return done;
                }
                "Esc" | "n" | "k" => b.dialog = None,
                _ => {}
            },
            Dialog::Link { .. } => {
                if matches!(code, "Esc" | "Enter" | "q") {
                    b.dialog = None;
                }
            }
            Dialog::Apps { folders, at } => match code {
                "Esc" | "q" => b.dialog = None,
                "Up" => *at = at.saturating_sub(1),
                "Down" => *at = (*at + 1).min(folders.len().saturating_sub(1)),
                "x" => {
                    if let Some(folder) = folders.get(*at).filter(|folder| folder.granted) {
                        return Do::AppEnd(folder.app.clone());
                    }
                }
                "a" => {
                    // (As much as it holds, and not less than the dock's default: the web page's "Allow again".)
                    if let Some(folder) = folders.get(*at).filter(|folder| !folder.granted) {
                        return Do::AppAllow(folder.app.clone(), folder.used.max(64 * 1024));
                    }
                }
                _ => {}
            },
        }
        Do::Nothing
    });
    redraw();
    match act {
        Do::Nothing => {}
        Do::Input(ask, text) => input_done(ask, text).await,
        Do::Upload(uploads) => {
            match device().send_chosen(uploads).await {
                Ok(()) => say(Ok("Uploading.".to_string())),
                Err(error) => say(Err(error)),
            }
            load_uploads().await;
            work().await;
        }
        Do::Cancel(uploads) => {
            for upload in uploads {
                let _ = plugin().upload_cancel(upload).await;
            }
            say(Ok("Nothing was uploaded.".to_string()));
            load_uploads().await;
        }
        Do::Tier(uploads, tier) => {
            if let Err(error) = device().set_tier(uploads, tier).await {
                say(Err(error));
            }
            load_uploads().await;
        }
        Do::Unpin(name, path) => {
            change(
                "Unpinning",
                format!("\"{name}\" left your files."),
                plugin().unpin(path),
            )
            .await
        }
        Do::AppEnd(app) => {
            change(
                "Stopping",
                format!("@{app} keeps no more files for you. What it kept is still in apps/{app}."),
                apps().app_end(app.clone(), false),
            )
            .await;
            show_apps().await;
        }
        Do::AppAllow(app, quota) => {
            change(
                "Allowing",
                format!("@{app} may keep up to {} of files for you.", human(quota)),
                apps().app_set_quota(app.clone(), quota),
            )
            .await;
            show_apps().await;
        }
    }
}

/// The apps that keep files for the user, read now, in a dialog.
async fn show_apps() {
    match apps().app_folders().await {
        Ok(folders) => with(|b| {
            let at = match &b.dialog {
                Some(Dialog::Apps { at, .. }) => (*at).min(folders.len().saturating_sub(1)),
                _ => 0,
            };
            b.dialog = Some(Dialog::Apps { folders, at });
        }),
        Err(error) => say(Err(error)),
    }
    redraw();
}

/// The keys of the uploads strip.
async fn strip_key(code: &str, at: usize) {
    let upload = with(|b| in_progress(b).get(at).map(|upload| (*upload).clone()));
    match code {
        "Tab" | "Esc" | "BackTab" => with(|b| b.strip = None),
        "Up" | "k" => with(|b| b.strip = Some(at.saturating_sub(1))),
        "Down" | "j" => {
            with(|b| b.strip = Some((at + 1).min(in_progress(b).len().saturating_sub(1))))
        }
        "Enter" | "c" => {
            if let Some(upload) = upload {
                // What was stored is not sent again.
                match device().send_chosen(vec![upload.id]).await {
                    Ok(()) => say(Ok("Continuing.".to_string())),
                    Err(error) => say(Err(error)),
                }
                load_uploads().await;
                work().await;
            }
        }
        "x" => {
            if let Some(upload) = upload {
                let result = plugin().upload_cancel(upload.id).await;
                say(result.map(|_| "The upload was cancelled.".to_string()));
                load_uploads().await;
            }
        }
        _ => {}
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
            // Who is signed in, and what the network is called (for the
            // website's address): the client's to say.
            if let Ok(identity) = term::ask_client().identity().await {
                with(|b| {
                    b.user = identity.user;
                    b.network = identity.network;
                });
            }
            if with(|b| b.user.is_empty()) {
                with(|b| b.landing = true);
                redraw();
            } else {
                open(String::new(), "/".to_string()).await;
                load_uploads().await;
            }
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        if with(|b| b.dialog.is_some()) {
            dialog_key(&key).await;
            return Ok(());
        }
        let code = key.code.as_str();
        if with(|b| b.landing) {
            match code {
                "Esc" | "q" => term::client().quit(),
                "s" => term::client().sign_in(host::service()),
                "g" | "@" => with(|b| b.dialog = Some(Dialog::Input(Ask::Account, String::new()))),
                _ => {}
            }
            redraw();
            return Ok(());
        }
        if let Some(at) = with(|b| b.strip) {
            strip_key(code, at).await;
            return Ok(());
        }
        let (mine, path, account, found) = with(|b| {
            (
                b.opened.mine,
                b.opened.path.clone(),
                b.opened.account.clone(),
                b.opened.found,
            )
        });
        if account.is_empty() {
            // Nothing is open: the folder could not be read.
            match code {
                "r" => open(String::new(), "/".to_string()).await,
                "g" | "@" => with(|b| b.dialog = Some(Dialog::Input(Ask::Account, String::new()))),
                "Esc" | "q" => term::client().quit(),
                _ => {}
            }
            redraw();
            return Ok(());
        }
        let up = |path: &str| (path != "/").then(|| parent(path));
        match code {
            "Up" | "k" => with(|b| b.selected = b.selected.saturating_sub(1)),
            "Down" | "j" => {
                let at_end = with(|b| {
                    let last = b.entries.len().saturating_sub(1);
                    let at_end = b.selected == last && b.more;
                    b.selected = (b.selected + 1).min(last);
                    at_end
                });
                if at_end {
                    read_on().await;
                    with(|b| b.selected = (b.selected + 1).min(b.entries.len().saturating_sub(1)));
                }
            }
            "PageUp" => with(|b| b.selected = b.selected.saturating_sub(10)),
            "PageDown" => with(|b| b.selected = (b.selected + 10).min(b.entries.len().saturating_sub(1))),
            "Home" => with(|b| b.selected = 0),
            "End" => with(|b| b.selected = b.entries.len().saturating_sub(1)),
            row if row.starts_with("row:") => {
                // A row pointed at: gone to; pointed at again, opened.
                if let Ok(row) = row[4..].parse::<usize>() {
                    let again = with(|b| std::mem::replace(&mut b.selected, row.min(b.entries.len().saturating_sub(1))) == row);
                    if again {
                        if let Some((entry, full)) = selected().filter(|(entry, _)| entry.kind == "folder") {
                            let _ = entry;
                            open(account, full).await;
                        }
                    }
                }
            }
            upload if upload.starts_with("upload:") => {
                if let Ok(at) = upload[7..].parse::<usize>() {
                    with(|b| b.strip = Some(at.min(in_progress(b).len().saturating_sub(1))));
                }
            }
            "Enter" | "Right" => match selected() {
                Some((entry, full)) if entry.kind == "folder" => open(account, full).await,
                Some(_) => say(Ok("d keeps this file on this computer; l shows its link.".to_string())),
                None => {}
            },
            "Left" | "Backspace" | "h" => {
                if let Some(above) = up(&path) {
                    open(account, above).await;
                }
            }
            // Back one level; at the top of the user's own files, out.
            "Esc" => match up(&path) {
                Some(above) => open(account, above).await,
                None if !mine && !with(|b| b.user.is_empty()) => open(String::new(), "/".to_string()).await,
                None => term::client().quit(),
            },
            "q" => term::client().quit(),
            "g" | "@" => with(|b| b.dialog = Some(Dialog::Input(Ask::Account, String::new()))),
            // The apps that keep files for the user (their own files only).
            "a" if mine => show_apps().await,
            "Tab" => with(|b| {
                if !in_progress(b).is_empty() {
                    b.strip = Some(0);
                }
            }),
            "d" => match selected() {
                Some((entry, full)) if entry.kind == "file" => match device().keep(account, full).await {
                    Ok(Some(name)) => {
                        say(Ok(format!("Keeping \"{}\" on this computer as {name}.", entry.name)));
                        work().await;
                    }
                    Ok(None) => say(Ok("Nothing was kept.".to_string())),
                    Err(error) => say(Err(error)),
                },
                Some(_) => say(Ok("A whole folder is not kept on this computer from here yet: open it and keep its files.".to_string())),
                None => {}
            },
            "l" => {
                if let Some((entry, full)) = selected() {
                    let network = with(|b| b.network.clone());
                    with(|b| {
                        b.dialog = Some(Dialog::Link {
                            link: link_by_name(&network, &account, &full, entry.kind == "folder"),
                            by_content: format!("https://ipfs.{network}/ipfs/{}", entry.handle),
                        })
                    });
                }
            }
            // The website: what is kept at `site` becomes what its address shows.
            "w" if with(|b| can_publish(&b.opened)) => publish_site().await,
            // ---- what changes the user's own files ----
            "n" | "u" | "p" | "r" | "m" | "c" | "x" if !mine => say(Ok(format!("These are {account}'s files: they can be looked at and downloaded."))),
            "n" => with(|b| b.dialog = Some(Dialog::Input(Ask::NewFolder, String::new()))),
            "u" => choose(path, false).await,
            "p" => with(|b| b.dialog = Some(Dialog::Input(Ask::Publish, "site".to_string()))),
            "r" | "m" | "c" | "x" if !found => {}
            "r" => {
                if let Some((entry, _)) = selected() {
                    with(|b| b.dialog = Some(Dialog::Input(Ask::Rename(entry.name.clone()), entry.name)));
                }
            }
            "m" => {
                if let Some((entry, _)) = selected() {
                    with(|b| b.dialog = Some(Dialog::Input(Ask::Move(entry.name), path)));
                }
            }
            "c" => {
                if let Some((entry, _)) = selected() {
                    let copy = match entry.name.rsplit_once('.') {
                        Some((stem, end)) if !stem.is_empty() => format!("{stem} copy.{end}"),
                        _ => format!("{} copy", entry.name),
                    };
                    with(|b| b.dialog = Some(Dialog::Input(Ask::Copy(entry.name), copy)));
                }
            }
            "x" => {
                if let Some((entry, full)) = selected() {
                    // What comes back, before anything is unpinned.
                    match plugin().estimate_unpin(full.clone()).await {
                        Ok(Some(cost)) => with(|b| b.dialog = Some(Dialog::Unpin { name: entry.name, path: full, folder: entry.kind == "folder", cost })),
                        Ok(None) => reload().await,
                        Err(error) => say(Err(error)),
                    }
                }
            }
            _ => {}
        }
        redraw();
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        let step = match mouse.kind.as_str() {
            "scroll-up" => -3i64,
            "scroll-down" => 3,
            _ => return Ok(()),
        };
        with(|b| {
            b.selected = (b.selected as i64 + step)
                .clamp(0, b.entries.len().saturating_sub(1) as i64)
                as usize
        });
        redraw();
        Ok(())
    }
}

impl EventsHandler for View {
    async fn folder_changed(&self, _account: String, _path: String) -> Result<()> {
        reload().await;
        Ok(())
    }
    async fn upload_changed(&self, _id: String) -> Result<()> {
        load_uploads().await;
        // (Another view of the user's may have been the one asking.)
        work().await;
        Ok(())
    }
}

impl LocalEventsHandler for View {
    async fn download_changed(
        &self,
        name: String,
        written: u64,
        size: u64,
        error: String,
    ) -> Result<()> {
        with(|b| {
            b.kept.retain(|kept| kept.name != name);
            b.kept.push(Kept {
                name,
                written,
                size,
                error,
            });
        });
        redraw();
        Ok(())
    }
    async fn said(&self, text: String, failed: bool) -> Result<()> {
        say(if failed {
            Err(pcp::Error::new(text))
        } else {
            Ok(text)
        });
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            return term::view::api_dispatch(&View, &m.method, &m.body).await;
        }
        match api::events::api_dispatch(&View, &m.method, &m.body).await {
            Err(error) if error.is_unknown_method() => local::events::api_dispatch(&View, &m.method, &m.body).await,
            answer => answer,
        }
    },
}
