//! Chat on a terminal: `chat`'s `/cli/cli.wasm`.
//!
//! The conversations, one conversation, writing text, a new message to an
//! account, and a request's two answers. Keyboard only.
//!
//! IT HOLDS NO LOGIC. Every key is a call to its own app's client plugin
//! (`chat-client-api`, the same one the page uses), and it reads again
//! when the plugin says something changed. It seals nothing, opens
//! nothing and reaches no chain: [`Plugin`] is all it has of the plugin,
//! and a name that is typed is judged by the plugin (`people`), not here.
//!
//! THE KEYS OF THE ACCOUNT are its vault's. `open` is asked and what
//! stands in the way is said in plain words ([`draw::gate`]): a terminal
//! that was signed in through the browser has what the plugin needs; one
//! signed in from a key file has not, and is told to sign in through the
//! browser.
//!
//! HOW IT IS BUILT. What is shown is [`Screenful`]; [`draw::draw`] makes
//! lines of it and of the size, and nothing else. What happens is an
//! [`Input`] (a key, an event of the plugin's, the answer of a call that
//! was started), and [`act`] is the whole of what the view does with one,
//! given the plugin: the tests give it a plugin of their own. Inputs are
//! taken one at a time, in the order they came. A call that takes as long
//! as a transaction (`send_text`, `mark_read`, `sync`) is a [`Job`]: it is
//! started, the keys go on, and its answer comes back as an input.
//!
//! WHAT A TERMINAL DOES NOT DO is on the help screen ([`draw::HELP`]):
//! calls, pictures, the making and members of groups, rooms. It never says
//! `intro_state`, answers no `rtc_*`/`call_*` event and sends no knock:
//! it has no introducer and no connection of its own, so from here
//! everything travels as the plugin sends it without them.

pub mod draw;

pub use chat_client_api as api;

use api::events::ApiHandler as EventsHandler;
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, Connection, Page, Remote, Result};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;
use std::collections::VecDeque;

/// How many conversations are read at once, and how many messages.
pub const LIST_PAGE: u32 = 50;
pub const THREAD_PAGE: u32 = 50;

/// What the view asks of Chat's client plugin: these methods of
/// `chat-client-api`, with its own types, and nothing else.
#[allow(async_fn_in_trait)]
pub trait Plugin {
    async fn open(&self) -> Result<api::Status>;
    async fn status(&self) -> Result<api::Status>;
    async fn sync(&self) -> Result<u32>;
    async fn conversations(&self, page: Page) -> Result<Connection<api::ConvLine>>;
    async fn conversation(&self, conv: String) -> Result<api::ConvInfo>;
    async fn messages(&self, conv: String, page: Page) -> Result<Connection<api::MessageLine>>;
    async fn send_text(&self, conv: String, text: String) -> Result<String>;
    async fn mark_read(&self, conv: String) -> Result<()>;
    async fn set_draft(&self, conv: String, text: String) -> Result<()>;
    async fn open_dm(&self, account: String) -> Result<String>;
    async fn accept_request(&self, conv: String) -> Result<()>;
    async fn decline_request(&self, conv: String) -> Result<()>;
    async fn people(&self, filter: String) -> Result<Vec<api::Person>>;
    async fn knocks(&self) -> Result<Vec<String>>;
    async fn calls(&self) -> Result<Vec<api::CallInfo>>;
}

/// The app's own plugin, through the host.
pub struct Chat;

fn plugin() -> api::api::Proxy<Remote> {
    // (No time limit: a transaction may wait for the person's word.)
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

impl Plugin for Chat {
    async fn open(&self) -> Result<api::Status> {
        plugin().open().await
    }
    async fn status(&self) -> Result<api::Status> {
        plugin().status().await
    }
    async fn sync(&self) -> Result<u32> {
        plugin().sync().await
    }
    async fn conversations(&self, page: Page) -> Result<Connection<api::ConvLine>> {
        plugin().conversations(page).await
    }
    async fn conversation(&self, conv: String) -> Result<api::ConvInfo> {
        plugin().conversation(conv).await
    }
    async fn messages(&self, conv: String, page: Page) -> Result<Connection<api::MessageLine>> {
        plugin().messages(conv, page).await
    }
    async fn send_text(&self, conv: String, text: String) -> Result<String> {
        plugin().send_text(conv, text, None, Vec::new()).await
    }
    async fn mark_read(&self, conv: String) -> Result<()> {
        plugin().mark_read(conv).await
    }
    async fn set_draft(&self, conv: String, text: String) -> Result<()> {
        plugin().set_draft(conv, text).await
    }
    async fn open_dm(&self, account: String) -> Result<String> {
        plugin().open_dm(account).await
    }
    async fn accept_request(&self, conv: String) -> Result<()> {
        plugin().accept_request(conv).await
    }
    async fn decline_request(&self, conv: String) -> Result<()> {
        plugin().decline_request(conv).await
    }
    async fn people(&self, filter: String) -> Result<Vec<api::Person>> {
        plugin().people(filter).await
    }
    async fn knocks(&self) -> Result<Vec<String>> {
        plugin().knocks().await
    }
    async fn calls(&self) -> Result<Vec<api::CallInfo>> {
        plugin().calls().await
    }
}

/// One conversation on the screen.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Thread {
    pub info: api::ConvInfo,
    /// Oldest first.
    pub messages: Vec<api::MessageLine>,
    /// The cursor of the page above what is read, where there is one.
    pub earlier: Option<String>,
    /// What is being typed.
    pub input: String,
    /// How many rows up from its end the thread is shown.
    pub up: usize,
    /// Who said they are writing here.
    pub typing: Vec<String>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub enum Mode {
    #[default]
    List,
    Thread(Thread),
    /// A new message: the name being typed, whom the plugin offers for it,
    /// which of them is chosen, and whether the plugin was asked about
    /// what is typed now.
    New {
        typed: String,
        people: Vec<api::Person>,
        at: usize,
        asked: bool,
    },
}

/// Everything that is shown.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Screenful {
    pub status: api::Status,
    /// `open` was answered.
    pub opened: bool,
    /// Why Chat could not start, where `open` failed: a sentence.
    pub trouble: String,
    /// The requests first, then the conversations, each in the plugin's order.
    pub lines: Vec<api::ConvLine>,
    /// The cursor after the conversations that are read, where there are more.
    pub more: Option<String>,
    pub selected: usize,
    /// Who knocked: "X wants to write to you".
    pub knocks: Vec<String>,
    /// The calls on this device that have not ended.
    pub calls: Vec<api::CallInfo>,
    pub mode: Mode,
    pub help: bool,
    pub help_up: usize,
    pub message: String,
    pub failed: bool,
    /// The clock, for "Today" and "Yesterday".
    pub now_ms: u64,
    pub cols: u16,
    pub rows: u16,
}

/// Something that happened.
#[derive(Clone, PartialEq, Debug)]
pub enum Input {
    /// The view started: open Chat.
    Start,
    Key(Key),
    /// The plugin's events.
    Changed(String),
    Status,
    SyncWanted,
    Knock,
    Typing {
        conv: String,
        account: String,
        on: bool,
    },
    Call(api::CallInfo),
    /// `send_text` answered.
    Sent {
        conv: String,
        text: String,
        result: Result<String>,
    },
}

/// A call that is started and not waited for.
#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    Send {
        conv: String,
        text: String,
    },
    MarkRead(String),
    Sync,
    /// The client's own sign-in screen, then Chat again.
    SignIn,
}

/// What [`act`] leaves to be done.
#[derive(Default, PartialEq, Debug)]
pub struct Out {
    pub jobs: Vec<Job>,
    pub quit: bool,
}

/// A refusal in words for a person: never the failure as it travelled.
pub fn said(error: &pcp::Error) -> String {
    match error.kind() {
        pcp::kind::VAULT_LOCKED => "Your vault is locked on this device, so nothing can be opened or sealed here. Unlock it (clpsi key unlock, with your account), or, where this terminal was signed in from a key file, sign out and sign in again through the browser with your passkey.".to_string(),
        pcp::kind::VAULT_APART => "Your vault cannot be reached from here, so nothing can be opened or sealed.".to_string(),
        pcp::kind::OTHER_PASSKEY => "This device signed in with another passkey than the one your account's keys were made with: it cannot open your messages.".to_string(),
        pcp::kind::NOT_SIGNED_IN => "Nobody is signed in.".to_string(),
        pcp::kind::UNKNOWN_OUTCOME => "No answer came: it may still have happened. Read again to see.".to_string(),
        // (The host has no such service: a terminal client from before accounts had key roots.)
        _ if error.is_unknown_method() => "This terminal client and Chat do not fit each other: one is older than the other needs. Update clpsi, then open Chat again.".to_string(),
        _ if error.is_timeout() => "No answer came: it may still have happened. Read again to see.".to_string(),
        _ if error.text().trim().is_empty() => "That did not work.".to_string(),
        _ => draw::clean(error.text(), false),
    }
}

fn fail(shown: &mut Screenful, error: &pcp::Error) {
    (shown.message, shown.failed) = (said(error), true);
}

fn say(shown: &mut Screenful, text: &str) {
    (shown.message, shown.failed) = (text.to_string(), false);
}

fn ready(shown: &Screenful) -> bool {
    !shown.status.user.is_empty() && shown.status.keys == api::keys::READY
}

/// Nobody is signed in (and that, not a failure, is why Chat is not open).
fn signed_out(shown: &Screenful) -> bool {
    shown.opened && shown.trouble.is_empty() && shown.status.user.is_empty()
}

fn thread_of(shown: &mut Screenful) -> Option<&mut Thread> {
    match &mut shown.mode {
        Mode::Thread(thread) => Some(thread),
        _ => None,
    }
}

/// Reads the list, who knocked and the calls again.
async fn reload_list(shown: &mut Screenful, plugin: &impl Plugin) {
    let keep = shown
        .lines
        .get(shown.selected)
        .map(|line| line.conv.clone());
    match plugin.conversations(Page::first(LIST_PAGE)).await {
        Ok(page) => {
            shown.more = page
                .page_info
                .has_next_page
                .then(|| page.page_info.end_cursor.clone());
            shown.lines = page.edges.into_iter().map(|edge| edge.node).collect();
            // (The requests above the conversations, as on the page; each in the plugin's order.)
            shown.lines.sort_by_key(|line| !line.request);
            let last = shown.lines.len().saturating_sub(1);
            shown.selected = keep
                .and_then(|conv| shown.lines.iter().position(|line| line.conv == conv))
                .unwrap_or(shown.selected.min(last));
        }
        Err(error) => fail(shown, &error),
    }
    if let Ok(knocks) = plugin.knocks().await {
        shown.knocks = knocks;
    }
    if let Ok(calls) = plugin.calls().await {
        shown.calls = calls
            .into_iter()
            .filter(|call| call.state != api::call_state::ENDED)
            .collect();
    }
}

async fn more_conversations(shown: &mut Screenful, plugin: &impl Plugin) {
    let Some(cursor) = shown.more.clone() else {
        return;
    };
    match plugin.conversations(Page::after(LIST_PAGE, cursor)).await {
        Ok(page) => {
            shown.more = page
                .page_info
                .has_next_page
                .then(|| page.page_info.end_cursor.clone());
            shown
                .lines
                .extend(page.edges.into_iter().map(|edge| edge.node));
            shown.lines.sort_by_key(|line| !line.request);
        }
        Err(error) => fail(shown, &error),
    }
}

async fn read_thread(
    plugin: &impl Plugin,
    conv: &str,
    newest: u32,
) -> Result<(api::ConvInfo, Vec<api::MessageLine>, Option<String>)> {
    let info = plugin.conversation(conv.to_string()).await?;
    let page = plugin
        .messages(conv.to_string(), Page::last(newest))
        .await?;
    let earlier = page
        .page_info
        .has_previous_page
        .then(|| page.page_info.start_cursor.clone());
    Ok((
        info,
        page.edges.into_iter().map(|edge| edge.node).collect(),
        earlier,
    ))
}

/// Opens a conversation: it is read, and marked read unless it is a request.
async fn open_thread(shown: &mut Screenful, plugin: &impl Plugin, conv: String, out: &mut Out) {
    match read_thread(plugin, &conv, THREAD_PAGE).await {
        Ok((info, messages, earlier)) => {
            if !info.request {
                out.jobs.push(Job::MarkRead(conv));
            }
            let input = if draw::writable(&info) {
                info.draft.clone()
            } else {
                String::new()
            };
            shown.mode = Mode::Thread(Thread {
                info,
                messages,
                earlier,
                input,
                ..Default::default()
            });
        }
        Err(error) => fail(shown, &error),
    }
}

/// Reads the conversation on the screen again. What is typed stays.
async fn reload_thread(shown: &mut Screenful, plugin: &impl Plugin, out: &mut Out) {
    let Some(thread) = thread_of(shown) else {
        return;
    };
    let (conv, newest) = (
        thread.info.conv.clone(),
        thread.messages.last().map(|line| line.id.clone()),
    );
    let count = (thread.messages.len() as u32).clamp(THREAD_PAGE, pcp::page::MAX_PAGE);
    match read_thread(plugin, &conv, count).await {
        Ok((info, messages, earlier)) => {
            let Some(thread) = thread_of(shown) else {
                return;
            };
            // (Every change of it while it is on the screen is read: said once for each new last line.)
            if !info.request && messages.last().map(|line| &line.id) != newest.as_ref() {
                out.jobs.push(Job::MarkRead(conv));
            }
            (thread.info, thread.messages, thread.earlier) = (info, messages, earlier);
            let most = draw::max_up(shown, shown.cols, shown.rows);
            if let Some(thread) = thread_of(shown) {
                thread.up = thread.up.min(most);
            }
        }
        Err(error) => fail(shown, &error),
    }
}

async fn earlier_messages(shown: &mut Screenful, plugin: &impl Plugin) {
    let Some(thread) = thread_of(shown) else {
        return;
    };
    let (Some(cursor), conv) = (thread.earlier.clone(), thread.info.conv.clone()) else {
        return;
    };
    match plugin
        .messages(conv, Page::before(THREAD_PAGE, cursor))
        .await
    {
        Ok(page) => {
            let Some(thread) = thread_of(shown) else {
                return;
            };
            thread.earlier = page
                .page_info
                .has_previous_page
                .then(|| page.page_info.start_cursor.clone());
            let mut messages: Vec<api::MessageLine> =
                page.edges.into_iter().map(|edge| edge.node).collect();
            messages.append(&mut thread.messages);
            thread.messages = messages;
        }
        Err(error) => fail(shown, &error),
    }
}

fn scroll(shown: &mut Screenful, by: isize) {
    let most = draw::max_up(shown, shown.cols, shown.rows) as isize;
    if let Some(thread) = thread_of(shown) {
        thread.up = (thread.up as isize + by).clamp(0, most) as usize;
    }
}

/// Opens Chat for the signed-in account: the plugin's `open`, which asks nobody anything.
async fn start(shown: &mut Screenful, plugin: &impl Plugin, out: &mut Out) {
    shown.trouble.clear();
    match plugin.open().await {
        Ok(status) => {
            shown.status = status;
            if ready(shown) {
                reload_list(shown, plugin).await;
            }
            if shown.status.pending > 0 {
                out.jobs.push(Job::Sync);
            }
        }
        Err(error) if error.kind() == pcp::kind::NOT_SIGNED_IN => {
            shown.status = api::Status::default()
        }
        Err(error) => shown.trouble = said(&error),
    }
    shown.opened = true;
}

/// A key that types: what is typed changed.
fn typed(text: &mut String, key: &Key) -> bool {
    match key.code.as_str() {
        "Backspace" => text.pop().is_some(),
        "Space" => {
            text.push(' ');
            true
        }
        code if code.chars().count() == 1 && !key.ctrl && !key.alt => {
            text.push_str(code);
            true
        }
        _ => false,
    }
}

/// Whom the plugin offers for what is typed. An account's name is written with or without its `@`.
async fn ask_people(shown: &mut Screenful, plugin: &impl Plugin, typed: String) {
    let filter = typed.trim().trim_start_matches('@').to_string();
    match plugin.people(filter).await {
        Ok(people) => {
            shown.mode = Mode::New {
                typed,
                people,
                at: 0,
                asked: true,
            }
        }
        Err(error) => {
            shown.mode = Mode::New {
                typed,
                people: Vec::new(),
                at: 0,
                asked: false,
            };
            fail(shown, &error);
        }
    }
}

async fn on_key(shown: &mut Screenful, plugin: &impl Plugin, key: Key, out: &mut Out) {
    let code = if key.code == " " {
        "Space"
    } else {
        key.code.as_str()
    };
    if shown.help {
        let page = draw::room(shown, shown.cols, shown.rows)
            .saturating_sub(1)
            .max(1);
        let most = draw::max_up(shown, shown.cols, shown.rows);
        match code {
            "Down" | "j" => shown.help_up = (shown.help_up + 1).min(most),
            "Up" | "k" => shown.help_up = shown.help_up.saturating_sub(1),
            "PageDown" | "Space" => shown.help_up = (shown.help_up + page).min(most),
            "PageUp" => shown.help_up = shown.help_up.saturating_sub(page),
            _ => (shown.help, shown.help_up) = (false, 0),
        }
        return;
    }
    say(shown, "");
    if draw::gate(shown).is_some() {
        match code {
            "q" | "Esc" => out.quit = true,
            "?" => shown.help = true,
            "r" => start(shown, plugin, out).await,
            "s" if signed_out(shown) => out.jobs.push(Job::SignIn),
            _ => {}
        }
        return;
    }
    match std::mem::take(&mut shown.mode) {
        Mode::List => {
            let line = shown.lines.get(shown.selected).cloned();
            match (code, line) {
                ("q" | "Esc", _) => out.quit = true,
                ("?", _) => shown.help = true,
                ("Up" | "k", _) => shown.selected = shown.selected.saturating_sub(1),
                ("Down" | "j", _) => {
                    if shown.selected + 1 >= shown.lines.len() {
                        more_conversations(shown, plugin).await;
                    }
                    shown.selected = (shown.selected + 1).min(shown.lines.len().saturating_sub(1));
                }
                ("r", _) => {
                    reload_list(shown, plugin).await;
                    if let Ok(status) = plugin.status().await {
                        shown.status = status;
                    }
                    if shown.status.pending > 0 {
                        out.jobs.push(Job::Sync);
                    }
                }
                ("n", _) => ask_people(shown, plugin, String::new()).await,
                ("Enter", Some(line)) => open_thread(shown, plugin, line.conv, out).await,
                ("a", Some(line)) if line.request => {
                    match plugin.accept_request(line.conv.clone()).await {
                        Ok(()) => {
                            open_thread(shown, plugin, line.conv, out).await;
                            reload_list_behind(shown, plugin).await;
                        }
                        Err(error) => fail(shown, &error),
                    }
                }
                ("d", Some(line)) if line.request => {
                    match plugin.decline_request(line.conv).await {
                        Ok(()) => {
                            reload_list(shown, plugin).await;
                            say(shown, "Request deleted.");
                        }
                        Err(error) => fail(shown, &error),
                    }
                }
                _ => {}
            }
        }
        Mode::Thread(mut thread) => {
            let conv = thread.info.conv.clone();
            let (request, writable) = (thread.info.request, draw::writable(&thread.info));
            match code {
                "Esc" => {
                    // (The draft is the plugin's to keep: given when the conversation is left.)
                    if writable && thread.input != thread.info.draft {
                        let _ = plugin.set_draft(conv, thread.input).await;
                    }
                    reload_list(shown, plugin).await;
                }
                "q" if !writable => reload_list(shown, plugin).await,
                "PageUp" | "PageDown" | "Up" | "Down" => {
                    shown.mode = Mode::Thread(thread);
                    let page = draw::room(shown, shown.cols, shown.rows)
                        .saturating_sub(1)
                        .max(1) as isize;
                    let up = thread_of(shown).map_or(0, |thread| thread.up);
                    if matches!(code, "PageUp" | "Up")
                        && up >= draw::max_up(shown, shown.cols, shown.rows)
                    {
                        earlier_messages(shown, plugin).await;
                    }
                    scroll(
                        shown,
                        match code {
                            "PageUp" => page,
                            "PageDown" => -page,
                            "Up" => 1,
                            _ => -1,
                        },
                    );
                }
                "r" if key.ctrl => {
                    shown.mode = Mode::Thread(thread);
                    reload_thread(shown, plugin, out).await;
                }
                "a" if request => match plugin.accept_request(conv.clone()).await {
                    Ok(()) => {
                        shown.mode = Mode::Thread(thread);
                        open_thread(shown, plugin, conv, out).await;
                    }
                    Err(error) => {
                        shown.mode = Mode::Thread(thread);
                        fail(shown, &error);
                    }
                },
                "d" if request => match plugin.decline_request(conv).await {
                    Ok(()) => {
                        reload_list(shown, plugin).await;
                        say(shown, "Request deleted.");
                    }
                    Err(error) => {
                        shown.mode = Mode::Thread(thread);
                        fail(shown, &error);
                    }
                },
                "Enter" if writable => {
                    let text = std::mem::take(&mut thread.input);
                    if text.trim().is_empty() {
                        thread.input = text;
                    } else {
                        // (Sent through the plugin: by the mailbox or directly is its business.)
                        out.jobs.push(Job::Send { conv, text });
                        thread.up = 0;
                    }
                    shown.mode = Mode::Thread(thread);
                }
                _ => {
                    if writable {
                        typed(&mut thread.input, &key);
                    }
                    shown.mode = Mode::Thread(thread);
                }
            }
        }
        Mode::New {
            typed: mut name,
            people,
            at,
            asked,
        } => {
            let offered: Vec<&api::Person> = people
                .iter()
                .filter(|person| person.state != api::person::NO_ACCOUNT)
                .collect();
            match code {
                "Esc" => {}
                "Up" => {
                    shown.mode = Mode::New {
                        typed: name,
                        at: at.saturating_sub(1),
                        people,
                        asked,
                    }
                }
                "Down" => {
                    shown.mode = Mode::New {
                        typed: name,
                        at: (at + 1).min(offered.len().saturating_sub(1)),
                        people,
                        asked,
                    }
                }
                "Enter" => match offered.get(at).map(|person| person.account.clone()) {
                    // (Nobody is offered: the plugin is asked about what is typed, and the screen says what it said.)
                    None => ask_people(shown, plugin, name).await,
                    Some(account) => match plugin.open_dm(account).await {
                        Ok(conv) => {
                            open_thread(shown, plugin, conv, out).await;
                            if !matches!(shown.mode, Mode::Thread(_)) {
                                shown.mode = Mode::New {
                                    typed: name,
                                    people,
                                    at,
                                    asked,
                                };
                            }
                        }
                        Err(error) => {
                            shown.mode = Mode::New {
                                typed: name,
                                people,
                                at,
                                asked,
                            };
                            fail(shown, &error);
                        }
                    },
                },
                _ => {
                    if typed(&mut name, &key) {
                        ask_people(shown, plugin, name).await;
                    } else {
                        shown.mode = Mode::New {
                            typed: name,
                            people,
                            at,
                            asked,
                        };
                    }
                }
            }
        }
    }
}

/// The list, read while something else is on the screen: a failure of it is not said over that.
async fn reload_list_behind(shown: &mut Screenful, plugin: &impl Plugin) {
    let (message, failed) = (shown.message.clone(), shown.failed);
    reload_list(shown, plugin).await;
    (shown.message, shown.failed) = (message, failed);
}

/// What the view does with one thing that happened.
pub async fn act(shown: &mut Screenful, plugin: &impl Plugin, input: Input) -> Out {
    let mut out = Out::default();
    match input {
        Input::Start => start(shown, plugin, &mut out).await,
        Input::Key(key) => on_key(shown, plugin, key, &mut out).await,
        Input::Changed(conv) if ready(shown) => {
            match thread_of(shown).map(|thread| thread.info.conv.clone()) {
                Some(open) if conv.is_empty() || conv == open => {
                    // (Somebody whose message came has stopped writing it.)
                    if let Some(thread) = thread_of(shown) {
                        thread.typing.clear();
                    }
                    reload_thread(shown, plugin, &mut out).await;
                }
                Some(_) => {}
                None => reload_list_behind(shown, plugin).await,
            }
        }
        Input::Changed(_) => {}
        Input::Status => match plugin.status().await {
            Ok(status) => {
                let was = ready(shown);
                shown.status = status;
                if ready(shown) && !was {
                    reload_list(shown, plugin).await;
                }
                if !ready(shown) {
                    // (Chat closed: what was read is not shown any more.)
                    (shown.mode, shown.lines, shown.more, shown.selected) =
                        (Mode::List, Vec::new(), None, 0);
                } else if shown.status.pending > 0 {
                    out.jobs.push(Job::Sync);
                }
            }
            Err(error) => fail(shown, &error),
        },
        Input::SyncWanted => out.jobs.push(Job::Sync),
        Input::Knock => {
            if let Ok(knocks) = plugin.knocks().await {
                shown.knocks = knocks;
            }
        }
        Input::Typing { conv, account, on } => {
            if let Some(thread) = thread_of(shown).filter(|thread| thread.info.conv == conv) {
                thread.typing.retain(|who| *who != account);
                if on {
                    thread.typing.push(account);
                }
            }
        }
        Input::Call(info) => {
            shown.calls.retain(|call| call.call != info.call);
            if info.state != api::call_state::ENDED {
                shown.calls.push(info);
            }
        }
        Input::Sent { conv, text, result } => {
            let open = thread_of(shown).is_some_and(|thread| thread.info.conv == conv);
            match result {
                Ok(_) if open => reload_thread(shown, plugin, &mut out).await,
                Ok(_) => {}
                Err(error) => {
                    // (Refused before it was kept anywhere: what was typed is given back.)
                    fail(shown, &error);
                    if let Some(thread) =
                        thread_of(shown).filter(|thread| open && thread.input.is_empty())
                    {
                        thread.input = text;
                    }
                }
            }
        }
    }
    out
}

/// Does a job; what it answered, where the view shows something of it.
pub async fn run(plugin: &impl Plugin, job: Job) -> Option<Input> {
    match job {
        Job::Send { conv, text } => {
            let result = plugin.send_text(conv.clone(), text.clone()).await;
            Some(Input::Sent { conv, text, result })
        }
        Job::MarkRead(conv) => {
            let _ = plugin.mark_read(conv).await;
            None
        }
        Job::Sync => {
            let _ = plugin.sync().await;
            None
        }
        Job::SignIn => None,
    }
}

/// The keys that do something here, for the client's bar.
pub fn hint(shown: &Screenful) -> &'static str {
    if shown.help {
        return "Up/Down scroll   any other key: back";
    }
    if draw::gate(shown).is_some() {
        return if signed_out(shown) {
            "s sign in   ? help   q leave"
        } else {
            "r try again   ? help   q leave"
        };
    }
    match &shown.mode {
        Mode::List
            if shown
                .lines
                .get(shown.selected)
                .is_some_and(|line| line.request) =>
        {
            "Enter read   a accept   d delete   n new message   r read again   ? help   q leave"
        }
        Mode::List => "Enter open   n new message   r read again   ? help   q leave",
        Mode::Thread(thread) if thread.info.request => {
            "a accept   d delete   PgUp/PgDn scroll   Esc back"
        }
        Mode::Thread(thread) if thread.info.left => "PgUp/PgDn scroll   Esc back",
        Mode::Thread(_) => "Enter send   PgUp/PgDn scroll   Ctrl+R read again   Esc back",
        Mode::New { .. } => "Enter open   Up/Down choose   Esc back",
    }
}

// ---------------------------------------------------------------------
// The module: the host's keys and the plugin's events become inputs, one
// at a time.

#[derive(Default)]
struct View {
    screen: Option<Screen>,
    shown: Screenful,
    size: (u16, u16),
    waiting: VecDeque<Input>,
    /// An input is being acted on.
    busy: bool,
    /// `sync` is on its way, and whether it was wanted again meanwhile.
    syncing: bool,
    sync_again: bool,
}

thread_local! {
    static VIEW: RefCell<View> = RefCell::new(View::default());
}

fn with<R>(f: impl FnOnce(&mut View) -> R) -> R {
    VIEW.with(|view| f(&mut view.borrow_mut()))
}

fn redraw() {
    let said = with(|view| {
        let mut screen = view.screen.take()?;
        let shown = view.shown.clone();
        screen.draw(|frame| {
            let area = frame.area();
            frame.render_widget(
                Paragraph::new(draw::draw(&shown, area.width, area.height)),
                area,
            );
        });
        view.screen = Some(screen);
        Some(hint(&view.shown))
    });
    if let Some(said) = said {
        term::client().hint(said.to_string());
    }
}

fn begin(job: Job) {
    match job {
        Job::SignIn => return term::client().sign_in(api::SERVICE.to_string()),
        // (One `sync` at a time; wanted while one is on its way, it is asked once more after it.)
        Job::Sync => {
            if with(|view| std::mem::replace(&mut view.syncing, true)) {
                return with(|view| view.sync_again = true);
            }
        }
        _ => {}
    }
    pcp::spawn(async move {
        let sync = job == Job::Sync;
        let answer = run(&Chat, job).await;
        if sync {
            let again = with(|view| {
                view.syncing = false;
                std::mem::take(&mut view.sync_again)
            });
            if again {
                begin(Job::Sync);
            }
        }
        if let Some(input) = answer {
            happened(input).await;
        }
        Ok(())
    });
}

/// Takes what happened in its turn: after what came before it.
async fn happened(input: Input) {
    if with(|view| {
        view.waiting.push_back(input);
        std::mem::replace(&mut view.busy, true)
    }) {
        return;
    }
    while let Some(input) = with(|view| view.waiting.pop_front()) {
        let mut shown = with(|view| view.shown.clone());
        (shown.cols, shown.rows) = with(|view| view.size);
        shown.now_ms = pcp::now_ms();
        let out = act(&mut shown, &Chat, input).await;
        with(|view| view.shown = shown);
        redraw();
        out.jobs.into_iter().for_each(begin);
        if out.quit {
            term::client().quit();
        }
    }
    with(|view| view.busy = false);
}

struct Handler;

impl ViewHandler for Handler {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|view| {
            view.size = (cols, rows);
            (view.shown.cols, view.shown.rows) = (cols, rows);
            match &mut view.screen {
                Some(screen) => {
                    screen.resize(cols, rows);
                    false
                }
                None => {
                    view.screen = Some(Screen::new(cols, rows));
                    true
                }
            }
        });
        redraw();
        if first {
            happened(Input::Start).await;
        }
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        happened(Input::Key(key)).await;
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        // (The wheel is the arrow keys.)
        let code = match mouse.kind.as_str() {
            "scroll-up" => "Up",
            "scroll-down" => "Down",
            _ => return Ok(()),
        };
        happened(Input::Key(Key {
            code: code.to_string(),
            ..Default::default()
        }))
        .await;
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        Ok(())
    }
}

impl EventsHandler for Handler {
    async fn changed(&self, conv: String) -> Result<()> {
        happened(Input::Changed(conv)).await;
        Ok(())
    }
    async fn status(&self) -> Result<()> {
        happened(Input::Status).await;
        Ok(())
    }
    async fn sync_wanted(&self) -> Result<()> {
        happened(Input::SyncWanted).await;
        Ok(())
    }
    async fn knock(&self, _from: String) -> Result<()> {
        happened(Input::Knock).await;
        Ok(())
    }
    async fn typing(&self, conv: String, account: String, on: bool) -> Result<()> {
        happened(Input::Typing { conv, account, on }).await;
        Ok(())
    }
    async fn call(&self, info: api::CallInfo) -> Result<()> {
        happened(Input::Call(info)).await;
        Ok(())
    }

    // What only a page can do (the dock's introducer, a connection to
    // another device, a call's media): a terminal has none of it, and
    // answers none of it.
    async fn peer_send(&self, _to: String, _instance: String, _bytes: Vec<u8>) -> Result<()> {
        Ok(())
    }
    async fn knock_wanted(&self) -> Result<()> {
        Ok(())
    }
    async fn rtc_offer(&self, _cid: String, _account: String, _device: String) -> Result<()> {
        Ok(())
    }
    async fn rtc_answer(
        &self,
        _cid: String,
        _account: String,
        _device: String,
        _sdp: String,
    ) -> Result<()> {
        Ok(())
    }
    async fn rtc_accept(&self, _cid: String, _sdp: String) -> Result<()> {
        Ok(())
    }
    async fn rtc_send(&self, _cid: String, _bytes: Vec<u8>) -> Result<()> {
        Ok(())
    }
    async fn rtc_close(&self, _cid: String) -> Result<()> {
        Ok(())
    }
    async fn call_offer(&self, _call: String, _leg: String, _account: String) -> Result<()> {
        Ok(())
    }
    async fn call_answer(
        &self,
        _call: String,
        _leg: String,
        _account: String,
        _sdp: String,
    ) -> Result<()> {
        Ok(())
    }
    async fn call_accept(&self, _call: String, _leg: String, _sdp: String) -> Result<()> {
        Ok(())
    }
    async fn call_close(&self, _call: String, _leg: String) -> Result<()> {
        Ok(())
    }
}

psibase_client_plugin::export! {
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&Handler, &m.method, &m.body).await
        } else {
            api::events::api_dispatch(&Handler, &m.method, &m.body).await
        }
    },
}

#[cfg(test)]
mod tests;
