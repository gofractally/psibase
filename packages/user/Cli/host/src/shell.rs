//! One terminal's session in a page: the views that are open, the one in
//! front, the landing page, and the routing of what views send.
//!
//! It is a port of two files of clpsi: `tui.rs` (`App`: what is in front,
//! the home key, Esc, the pointer, the bars) and `views.rs` (a view's
//! request to its app's plugin, the reply under the view's own number, a
//! plugin's events, a view's calls about its screen). Where a sentence is
//! shown to the user it is clpsi's sentence.
//!
//! What differs from clpsi, and why:
//! - Nothing is done here that waits: a module is fetched by the page, a
//!   plugin is asked through the supervisor's frame. What the page must do
//!   comes out as [`Cmd`]s, and what came of it comes back in a later call.
//! - The broker is not here. It is in the supervisor, where it is for every
//!   page. So "a view talks only to its own app's plugin" is said twice:
//!   here (a view's envelope to anybody else is refused in the broker's own
//!   words and never leaves), and by the supervisor's frame, which serves
//!   this page a channel per app and calls the broker as that app's view.
//! - Signing in, out and as another account are the browser's: a `Cmd`.
//! - A file of the user's is chosen in the browser's own chooser, never by
//!   a path: the question shown before it is this client's own.

use crate::driver::{Question, QuestionKind};
use crate::events::Connection;
use crate::screen::{self, Chrome, Grid};
use psibase_broker::reflect::Reflect;
use psibase_client_plugin::envelope::{view_address, Envelope, CANCEL, ERROR, HOST, LOGIN, OK, VAULT};
use psibase_client_plugin::term::{self, Key, Mouse};
use std::collections::{HashMap, HashSet, VecDeque};

/// The app that is the landing page.
pub const LANDING: &str = psibase_client_plugin::card::LANDING;

/// A running view: the page's number for the module, and which start of it.
struct View {
    member: u32,
    instance: u64,
    dead: bool,
}

/// A request a view made of its app's plugin, by the number the page was
/// given for it.
struct Asked {
    app: String,
    instance: u64,
    /// The number the view gave it (0: a notification, answered to nobody).
    local: u64,
    method: String,
}

/// Something the page must do. One flat record, so that it is plain JSON.
/// `c` says what:
/// - `load`: fetch and start `app`'s view and read its plugin's schema;
///   answered by [`Shell::loaded`] or [`Shell::failed`].
/// - `call`: `app`'s view asks its own app's plugin `method` with `args`
///   (JSON); answered by [`Shell::reply`] with `id`.
/// - `sign_in` (`app`: what to open afterwards, or empty), `sign_out`,
///   `switch` (`app`: the account): the browser's own rounds.
/// - `choose`: show the browser's file chooser for the question `id`
///   (`args`: "many" or "one"); answered by [`Shell::chosen`].
/// - `quit`: the session is done: the page leaves for the network's home.
/// - `reload`: who is signed in changed elsewhere: the page starts again.
#[derive(Debug, Clone, Default, PartialEq, Eq, psio::JsonText)]
pub struct Cmd {
    pub c: String,
    pub id: u32,
    pub app: String,
    pub method: String,
    pub args: String,
}

/// Delivers an envelope to the module the page numbered `member`, and
/// gives what it sent meanwhile. An error: it trapped.
pub trait ViewIo {
    fn deliver(&mut self, member: u32, envelope: &Envelope) -> Result<Vec<Envelope>, String>;
}

/// A file the view's old interface asked for (`term.file`): which request
/// of which start of which view waits for the bytes.
struct FileAsk {
    app: String,
    instance: u64,
    local: u64,
}

pub struct Shell {
    user: String,
    network: String,
    chain: String,
    /// The accounts this app has been entered as in this browser.
    accounts: Vec<String>,
    size: (u16, u16),
    /// The apps that have a terminal view (not the landing page).
    available: Vec<String>,
    /// The landing page, if its view can be shown here.
    home: Option<String>,
    open: Vec<String>,
    front: Option<String>,
    back: Option<String>,
    views: HashMap<String, View>,
    plugins: HashMap<String, Reflect>,
    loading: HashSet<String>,
    frames: HashMap<String, term::Frame>,
    hints: HashMap<String, String>,
    /// What the supervisor's frame says of each app's plugin: (status, reason).
    states: HashMap<String, (String, String)>,
    notice: String,
    esc_idle: u8,
    home_selected: usize,
    asked: HashMap<u32, Asked>,
    next_call: u32,
    next_instance: u64,
    queue: VecDeque<(String, Envelope)>,
    /// The client's own question, while one is open, and what it is for.
    question: Option<(Question, u32)>,
    files: HashMap<u32, FileAsk>,
    /// Whether the open question's chooser takes more than one file.
    files_many: bool,
    selected: usize,
    cmds: Vec<Cmd>,
    pub log: Vec<String>,
    over: bool,
}

/// The first row of the client's own list of apps.
const HOME_FIRST_ROW: u16 = 3;

impl Shell {
    /// `apps`: those whose site has a terminal view, the landing page among
    /// them if it has one.
    pub fn new(user: &str, network: &str, chain: &str, accounts: Vec<String>, apps: Vec<String>, size: (u16, u16)) -> Shell {
        let home = apps.iter().any(|app| app == LANDING).then(|| LANDING.to_string());
        let available = apps.into_iter().filter(|app| app != LANDING).collect();
        Shell {
            user: user.to_string(),
            network: network.to_string(),
            chain: chain.to_string(),
            accounts,
            size,
            available,
            home,
            open: Vec::new(),
            front: None,
            back: None,
            views: HashMap::new(),
            plugins: HashMap::new(),
            loading: HashSet::new(),
            frames: HashMap::new(),
            hints: HashMap::new(),
            states: HashMap::new(),
            notice: String::new(),
            esc_idle: 0,
            home_selected: 0,
            asked: HashMap::new(),
            next_call: 0,
            next_instance: 0,
            queue: VecDeque::new(),
            question: None,
            files: HashMap::new(),
            files_many: false,
            selected: 0,
            cmds: Vec::new(),
            log: Vec::new(),
            over: false,
        }
    }

    /// What is in front to begin with: the app asked for, or the landing page.
    pub fn first(&mut self, io: &mut dyn ViewIo, first: Option<&str>) {
        match first {
            Some(app) if self.known(app) => {
                // Opened by name from the landing page's address: F1 leads home.
                self.open(io, app);
            }
            Some(app) => {
                self.notice = format!("{app} has no view for a terminal");
                self.go_home(io);
            }
            None => self.go_home(io),
        }
    }

    /// What the page must do now; given once.
    pub fn take_cmds(&mut self) -> Vec<Cmd> {
        std::mem::take(&mut self.cmds)
    }

    fn cmd(&mut self, c: &str, id: u32, app: &str, method: &str, args: &str) {
        self.cmds.push(Cmd { c: c.to_string(), id, app: app.to_string(), method: method.to_string(), args: args.to_string() });
    }

    fn known(&self, app: &str) -> bool {
        self.available.iter().any(|a| a == app) || self.home.as_deref() == Some(app)
    }

    fn region(&self) -> (u16, u16) {
        let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
        (cols, rows)
    }

    /// A screen of the client's own in a view's place: an app that cannot
    /// be shown. Every other app keeps working; the way home is the client's.
    fn says(&mut self, app: &str, title: String, lines: &[String]) {
        let (cols, rows) = self.region();
        let line = |y: u16, text: String, fg: term::Color, style: u16| term::Run { x: 2, y, text, fg, bg: 0, style };
        let mut runs = vec![line(1, title, term::indexed(11), term::style::BOLD)];
        for (n, text) in lines.iter().enumerate() {
            runs.push(line(3 + n as u16, text.clone(), term::COLOR_DEFAULT, 0));
        }
        runs.push(line(4 + lines.len() as u16, "F1 (or Esc twice): back.".to_string(), term::indexed(8), 0));
        self.frames.insert(app.to_string(), term::Frame { cols, rows, runs, cursor: None, hits: None });
        self.hints.insert(app.to_string(), String::new());
    }

    // ------------------------------------------------------------ views

    /// Brings an app to the front, asking the page for its modules if this
    /// is the first time. What was in front stays live behind it.
    pub fn open(&mut self, io: &mut dyn ViewIo, app: &str) {
        self.front = Some(app.to_string());
        self.notice.clear();
        if !self.views.contains_key(app) {
            // (Until it is there the frame says "starting…", as clpsi's does.)
            if !self.frames.contains_key(app) && self.loading.insert(app.to_string()) {
                self.cmd("load", 0, app, "", "");
            }
            return;
        }
        let (cols, rows) = self.region();
        self.notify(io, app, "resize", psio::to_pssz(&(cols, rows)));
    }

    /// The page started `app`'s view as `member`, and read its plugin's
    /// packed schema (what the plugin's `schema` export gave).
    pub fn loaded(&mut self, io: &mut dyn ViewIo, app: &str, member: u32, schema: &[u8]) {
        if !self.loading.remove(app) {
            return;
        }
        match Reflect::new(app, schema) {
            Ok(reflect) => {
                self.plugins.insert(app.to_string(), reflect);
            }
            Err(error) => return self.cannot_show(io, app, &format!("{error:#}")),
        }
        self.next_instance += 1;
        let instance = self.next_instance;
        self.views.insert(app.to_string(), View { member, instance, dead: false });
        self.frames.remove(app);
        if !self.open.iter().any(|open| open == app) {
            self.open.push(app.to_string());
        }
        let login = Envelope {
            instance,
            from: HOST.to_string(),
            to: view_address(app),
            method: LOGIN.to_string(),
            body: psio::to_pssz(&(self.user.clone(), app.to_string(), self.chain.clone())),
            ..Envelope::default()
        };
        self.hand(io, app, login);
        let (cols, rows) = self.region();
        self.notify(io, app, "resize", psio::to_pssz(&(cols, rows)));
    }

    /// The page could not start `app`'s view: why, in words.
    pub fn failed(&mut self, io: &mut dyn ViewIo, app: &str, why: &str) {
        if self.loading.remove(app) {
            self.cannot_show(io, app, why);
        }
    }

    fn cannot_show(&mut self, io: &mut dyn ViewIo, app: &str, why: &str) {
        self.log.push(format!("{app}: {why}"));
        if self.home.as_deref() == Some(app) {
            // The landing page itself: the client's own list instead.
            self.home = None;
            self.notice = format!("{app} could not be opened: {why}");
            if self.front.as_deref() == Some(app) {
                self.front = None;
            }
            return;
        }
        self.says(app, format!("{app} cannot be shown here"), &[why.to_string(), "Nothing of it was started. Your other apps are not affected.".to_string()]);
        let _ = io;
    }

    /// Delivers to a view and queues what it sends in turn; then routes.
    fn hand(&mut self, io: &mut dyn ViewIo, app: &str, envelope: Envelope) {
        let Some(view) = self.views.get_mut(app) else { return };
        if view.dead || view.instance != envelope.instance {
            return;
        }
        match io.deliver(view.member, &envelope) {
            Ok(sent) => {
                for out in sent {
                    self.queue.push_back((app.to_string(), out));
                }
            }
            Err(error) => {
                view.dead = true;
                self.log.push(format!("{} stopped: {error}", view_address(app)));
                self.asked.retain(|_, asked| asked.app != app);
                self.says(app, format!("{app} stopped"), &[format!("Its part for a terminal failed: {error}."), "Your other apps are not affected. Load the page again to start it anew.".to_string()]);
            }
        }
        self.route(io);
    }

    /// A message to a view from the client itself (a key, a resize).
    fn notify(&mut self, io: &mut dyn ViewIo, app: &str, method: &str, body: Vec<u8>) {
        let Some(instance) = self.views.get(app).map(|view| view.instance) else { return };
        let envelope = Envelope { instance, from: HOST.to_string(), to: view_address(app), method: method.to_string(), body, ..Envelope::default() };
        self.hand(io, app, envelope);
    }

    /// Answers a view's request (`local`: the view's number for it).
    fn answer(&mut self, io: &mut dyn ViewIo, app: &str, instance: u64, local: u64, from: &str, result: Result<Vec<u8>, String>) {
        if local == 0 {
            return;
        }
        let (method, body) = match result {
            Ok(body) => (OK, body),
            Err(why) => (ERROR, psio::to_pssz(&why)),
        };
        let envelope = Envelope { instance, in_reply_to: Some(local), from: from.to_string(), to: view_address(app), method: method.to_string(), body, ..Envelope::default() };
        self.hand(io, app, envelope);
    }

    /// Routes what the views sent: a request to the view's own app's
    /// plugin leaves as a `call` for the page; a call about the screen is
    /// answered here; anything else is refused in the broker's words.
    fn route(&mut self, io: &mut dyn ViewIo) {
        while let Some((app, envelope)) = self.queue.pop_front() {
            // Only what the current start of the view says counts.
            let Some(instance) = self.views.get(&app).filter(|view| !view.dead).map(|view| view.instance) else { continue };
            if envelope.instance != instance {
                continue;
            }
            // A view is asked nothing: it has nothing to reply to.
            if envelope.in_reply_to.is_some() {
                continue;
            }
            if envelope.to == HOST {
                if envelope.request == 0 && envelope.method == CANCEL {
                    if let Ok(local) = psio::from_pssz::<u64>(&envelope.body) {
                        self.asked.retain(|_, asked| !(asked.app == app && asked.instance == instance && asked.local == local));
                    }
                    continue;
                }
                if let Some(result) = self.screen(io, &app, instance, envelope.request, &envelope.method, &envelope.body) {
                    self.answer(io, &app, instance, envelope.request, HOST, result);
                }
                continue;
            }
            // THE RULE, as the broker says it (rust/psibase_broker/src/broker.rs).
            if envelope.to == VAULT {
                self.answer(io, &app, instance, envelope.request, HOST, Err("the vault is not a module's to reach".to_string()));
                continue;
            }
            if envelope.to != app {
                self.answer(io, &app, instance, envelope.request, HOST, Err("a view talks only to its own app's plugin".to_string()));
                continue;
            }
            let args = match self.plugins.get(&app).map(|plugin| plugin.request_json(&envelope.method, &envelope.body)) {
                Some(Ok(args)) => args,
                Some(Err(error)) => {
                    self.answer(io, &app, instance, envelope.request, &app, Err(format!("{error:#}")));
                    continue;
                }
                None => continue,
            };
            self.next_call += 1;
            let id = self.next_call;
            self.asked.insert(id, Asked { app: app.clone(), instance, local: envelope.request, method: envelope.method.clone() });
            self.cmd("call", id, &app, &envelope.method, &args);
        }
    }

    /// The answer to a `call`: `text` is the result as JSON, or, not `ok`,
    /// the failure's text as the plugin or the host said it.
    pub fn reply(&mut self, io: &mut dyn ViewIo, id: u32, ok: bool, text: &str) {
        let Some(asked) = self.asked.remove(&id) else { return };
        let result = match ok {
            false => Err(text.to_string()),
            true => match self.plugins.get(&asked.app) {
                Some(plugin) => plugin.result_body(&asked.method, text).map_err(|error| format!("host: {error:#}")),
                None => return,
            },
        };
        let app = asked.app.clone();
        self.answer(io, &app, asked.instance, asked.local, &app, result);
    }

    /// An event `app`'s plugin emitted to its views: `json` is its
    /// arguments by name.
    pub fn event(&mut self, io: &mut dyn ViewIo, app: &str, name: &str, json: &str) {
        let body = match self.plugins.get(app).map(|plugin| plugin.event_body(name, json)) {
            Some(Ok(body)) => body,
            Some(Err(error)) => {
                self.log.push(format!("{app}: {error:#}"));
                return;
            }
            None => return,
        };
        // What an app in the background says the user would want to know.
        if name == "notice" && self.front.as_deref() != Some(app) {
            if let Ok((text,)) = psio::from_pssz::<(String,)>(&body) {
                self.notice = format!("{app}: {text}");
            }
        }
        let Some(instance) = self.views.get(app).map(|view| view.instance) else { return };
        let envelope = Envelope { instance, from: app.to_string(), to: view_address(app), method: name.to_string(), body, ..Envelope::default() };
        self.hand(io, app, envelope);
    }

    /// The app's plugin asks for its own view, for a decision the app
    /// explains (`host::present`): it comes to the front and is told which.
    pub fn present(&mut self, io: &mut dyn ViewIo, app: &str, route: &str, request: &str) {
        if !self.views.contains_key(app) {
            return;
        }
        self.open(io, app);
        self.notify(io, app, "present", psio::to_pssz(&(route.to_string(), request.to_string())));
    }

    /// What the supervisor's frame says of `app`'s plugin now. Another
    /// user than this session's: the session is over, the page starts again.
    pub fn state(&mut self, app: &str, status: &str, reason: &str, user: &str) {
        self.states.insert(app.to_string(), (status.to_string(), reason.to_string()));
        if user != self.user && !(status == "starting" && user.is_empty()) && !self.over {
            self.over = true;
            self.cmd("reload", 0, "", "", "");
        }
    }

    // ------------------------------------------- a view's calls to the client

    /// What a view asked of the client (`term::screen`). None: it is
    /// answered later (a file the user is choosing).
    fn screen(&mut self, io: &mut dyn ViewIo, app: &str, instance: u64, local: u64, method: &str, body: &[u8]) -> Option<Result<Vec<u8>, String>> {
        use term::screen::api::args as screen;
        match method {
            "frame" => {
                if let Ok(a) = psio::from_pssz::<screen::frame>(body) {
                    self.frames.insert(app.to_string(), a.frame);
                }
            }
            "hint" => {
                if let Ok(a) = psio::from_pssz::<screen::hint>(body) {
                    self.hints.insert(app.to_string(), a.text);
                }
            }
            "quit" => self.view_done(io, app),
            // The bytes of a file of the user's. On a terminal the user
            // names it by a path; a page has no paths: the user chooses it
            // in the browser's own chooser, after the client's own question.
            "file" => {
                self.next_call += 1;
                let id = self.next_call;
                if !self.ask_for_files(app, id, false) {
                    return Some(Err("host: another question is open".to_string()));
                }
                self.files.insert(id, FileAsk { app: app.to_string(), instance, local });
                return None;
            }
            "identity" => {
                let identity = term::Identity { user: self.user.clone(), network: self.network.clone(), accounts: self.accounts.clone() };
                return Some(Ok(psio::to_pssz(&identity)));
            }
            "apps" => {
                let entries: Vec<term::AppEntry> =
                    self.available.iter().map(|name| term::AppEntry { name: name.clone(), open: self.open.contains(name) }).collect();
                return Some(Ok(psio::to_pssz(&entries)));
            }
            "open" => {
                if let Ok(a) = psio::from_pssz::<screen::open>(body) {
                    match self.known(&a.app) {
                        true => self.open(io, &a.app),
                        // No silent fallback: said on the client's own bar.
                        false => self.notice = format!("{} has no view for a terminal", a.app),
                    }
                }
            }
            "sign_in" => {
                let then = psio::from_pssz::<screen::sign_in>(body).map(|a| a.then).unwrap_or_default();
                self.cmd("sign_in", 0, &then, "", "");
            }
            "switch_to" => {
                let to = psio::from_pssz::<screen::switch_to>(body).ok().map(|a| a.account).unwrap_or_default();
                if !self.accounts.contains(&to) {
                    return Some(Err("this browser has not been signed in to this app as that account".to_string()));
                }
                self.cmd("switch", 0, &to, "", "");
            }
            "sign_out" => self.cmd("sign_out", 0, "", "", ""),
            _ => return Some(Err("a view asks the host for nothing but its screen".to_string())),
        }
        Some(Ok(vec![]))
    }

    /// A view said it is done: the landing page ends the session; any
    /// other goes back to the landing page, and the home key leads back.
    fn view_done(&mut self, io: &mut dyn ViewIo, app: &str) {
        if self.home.as_deref() == Some(app) {
            self.quit();
        } else if self.front.as_deref() == Some(app) {
            self.back = Some(app.to_string());
            self.go_home(io);
        }
    }

    fn quit(&mut self) {
        if !self.over {
            self.over = true;
            self.cmd("quit", 0, "", "", "");
        }
    }

    // ------------------------------------------------------ the user's files

    /// The client's own question before the browser's chooser is shown:
    /// who asks is said in the client's colour, and the chooser opens on
    /// the user's own key (a browser shows one only then).
    /// False: another question is open, and this one is not asked.
    pub fn ask_for_files(&mut self, app: &str, id: u32, many: bool) -> bool {
        if self.question.is_some() || self.over {
            return false;
        }
        let what = if many { "files of yours" } else { "a file of yours" };
        let question = Question {
            app: app.to_string(),
            title: format!("{app} asks for {what}"),
            lines: vec![
                "You choose in your browser's own file chooser. The app is given".to_string(),
                "what you choose there and nothing else: no path, no other file.".to_string(),
            ],
            kind: QuestionKind::Ask { call: id as u64, choices: vec![if many { "Choose files" } else { "Choose a file" }.to_string(), "Choose nothing".to_string()] },
        };
        self.selected = 0;
        self.question = Some((question, id));
        self.files_many = many;
        true
    }

    /// A question that was not asked (another is open): nothing was chosen.
    pub fn refuse_files(&mut self, id: u32) {
        self.cmd("chosen_none", id, "", "", "");
    }

    fn drop_file(&mut self, id: u32) -> Option<FileAsk> {
        self.files.remove(&id)
    }

    /// The bytes of the file the user chose for a view's `term.file`, or
    /// why there are none.
    pub fn file(&mut self, io: &mut dyn ViewIo, id: u32, result: Result<Vec<u8>, String>) {
        let Some(ask) = self.drop_file(id) else { return };
        let result = result.and_then(|bytes| match bytes.len() > term::MAX_FILE {
            true => Err(format!("the file is larger than {} KiB", term::MAX_FILE / 1024)),
            false => Ok(psio::to_pssz(&bytes)),
        });
        let app = ask.app.clone();
        self.answer(io, &app, ask.instance, ask.local, HOST, result);
    }

    // ---------------------------------------------------------- navigation

    fn go_home(&mut self, io: &mut dyn ViewIo) {
        self.front = None;
        if let Some(home) = self.home.clone() {
            self.open(io, &home);
        }
    }

    fn at_home(&self) -> bool {
        self.front.is_none() || self.front == self.home
    }

    /// The home key (F1, Ctrl-G, a press on the bar's `clpsi`): from an app
    /// to the landing page; from there back to the app the user came from.
    /// It is the client's: no view is sent it.
    fn toggle_home(&mut self, io: &mut dyn ViewIo) {
        self.esc_idle = 0;
        if self.at_home() {
            if let Some(back) = self.back.take() {
                self.open(io, &back);
            }
        } else {
            self.back = self.front.clone();
            self.go_home(io);
        }
    }

    pub fn resize(&mut self, io: &mut dyn ViewIo, size: (u16, u16)) {
        if size == self.size {
            return;
        }
        self.size = size;
        let (cols, rows) = self.region();
        for app in self.open.clone() {
            self.notify(io, &app, "resize", psio::to_pssz(&(cols, rows)));
        }
    }

    /// A key: to the open question if there is one, and to nobody else
    /// then; the client's own (F1, Ctrl-G, Ctrl-C); otherwise to the view
    /// in front.
    pub fn key(&mut self, io: &mut dyn ViewIo, key: Key) {
        if self.over {
            return;
        }
        if let Some((question, id)) = self.question.clone() {
            let choices = question.choices().len();
            match key.code.as_str() {
                "Esc" => self.answer_question(io, id, false),
                "Enter" => self.answer_question(io, id, self.selected == 0),
                "Up" => self.selected = self.selected.saturating_sub(1),
                "Down" | "Tab" => self.selected = (self.selected + 1).min(choices.saturating_sub(1)),
                code => {
                    if let Some(n) = code.chars().next().and_then(|c| c.to_digit(10)).filter(|n| *n >= 1 && *n as usize <= choices) {
                        self.selected = n as usize - 1;
                    }
                }
            }
            return;
        }
        if key.ctrl && key.code.eq_ignore_ascii_case("c") {
            return self.quit();
        }
        let home_key = key.code == "F1" || (key.ctrl && key.code.eq_ignore_ascii_case("g"));
        if home_key {
            return self.toggle_home(io);
        }
        match self.front.clone() {
            Some(app) => {
                // Esc is the view's: back one level, and at its top level
                // it leaves. A view that does nothing with it twice in a
                // row is left by the client: no view can keep the user in.
                let esc = key.code == "Esc";
                let before = esc.then(|| self.frames.get(&app).cloned());
                let cmds = self.cmds.len();
                self.notify(io, &app, "key", psio::to_pssz(&(key,)));
                match before {
                    Some(before) => {
                        let nothing = self.front.as_deref() == Some(app.as_str()) && self.frames.get(&app).cloned() == before && self.cmds.len() == cmds && self.question.is_none();
                        self.esc_idle = if nothing { self.esc_idle + 1 } else { 0 };
                        if self.esc_idle >= 2 && !self.at_home() {
                            self.toggle_home(io);
                        }
                    }
                    None => self.esc_idle = 0,
                }
            }
            None => self.home_key(io, &key),
        }
    }

    fn answer_question(&mut self, io: &mut dyn ViewIo, id: u32, yes: bool) {
        self.question = None;
        self.selected = 0;
        match yes {
            // The page shows the chooser now, inside the user's own key press.
            true => {
                let many = if self.files_many { "many" } else { "one" };
                self.cmd("choose", id, "", "", many);
            }
            false => {
                self.cmd("chosen_none", id, "", "", "");
                self.file(io, id, Err("declined: no file was chosen".to_string()));
            }
        }
    }

    /// The client's own list (shown where the network's landing page has
    /// no view for a terminal): an app by its row or its number.
    fn home_key(&mut self, io: &mut dyn ViewIo, key: &Key) {
        let count = self.available.len();
        match key.code.as_str() {
            "q" => self.quit(),
            "Up" | "k" => self.home_selected = self.home_selected.saturating_sub(1),
            "Down" | "j" => self.home_selected = (self.home_selected + 1).min(count.saturating_sub(1)),
            "Enter" => self.open_listed(io, self.home_selected),
            "s" => self.cmd("sign_in", 0, "", "", ""),
            "o" if !self.user.is_empty() => self.cmd("sign_out", 0, "", "", ""),
            code => {
                if let Some(n) = code.chars().next().and_then(|c| c.to_digit(10)).filter(|n| *n >= 1 && *n as usize <= count) {
                    self.open_listed(io, n as usize - 1);
                }
            }
        }
    }

    fn open_listed(&mut self, io: &mut dyn ViewIo, index: usize) {
        let Some(app) = self.available.get(index).cloned() else { return };
        self.home_selected = index;
        self.open(io, &app);
    }

    pub fn mouse(&mut self, io: &mut dyn ViewIo, kind: &str, x: u16, y: u16) {
        if self.over || self.question.is_some() {
            return;
        }
        // The client's bar: its own regions, which no view declares or sees.
        if y == 0 {
            if kind == "down" {
                let (home, _, account) = screen::bar_regions(&self.bar_name(), &self.user, &self.network);
                if home.contains(&x) {
                    self.toggle_home(io);
                } else if account.contains(&x) {
                    self.cmd("sign_in", 0, "", "", "");
                }
            }
            return;
        }
        let (vx, vy, cols, rows) = screen::view_region(self.size.0, self.size.1);
        if x < vx || y < vy || x >= vx + cols || y >= vy + rows {
            return;
        }
        match self.front.clone() {
            Some(app) => {
                // A press on a region the view declared for what it drew
                // is the key that region stands for: the same message.
                let key = match kind {
                    "down" => self.frames.get(&app).and_then(|frame| frame.hit_at(x - vx, y - vy)).map(str::to_string),
                    _ => None,
                };
                if let Some(code) = key {
                    return self.key(io, Key { code, ctrl: false, alt: false });
                }
                let mouse = Mouse { kind: kind.to_string(), x: x - vx, y: y - vy };
                self.notify(io, &app, "mouse", psio::to_pssz(&(mouse,)));
            }
            None if kind == "down" => {
                if let Some(index) = (y - vy).checked_sub(HOME_FIRST_ROW).map(usize::from).filter(|i| *i < self.available.len()) {
                    self.open_listed(io, index);
                }
            }
            None => {}
        }
    }

    // -------------------------------------------------------------- drawing

    fn bar_name(&self) -> String {
        self.front.clone().unwrap_or_else(|| "home".to_string())
    }

    /// The client's own list, as a frame.
    fn home(&self) -> term::Frame {
        let (cols, rows) = self.region();
        let mut runs = Vec::new();
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| runs.push(term::Run { x: 2, y, text, fg, bg: 0, style });
        line(1, "Your apps".to_string(), 15, term::style::BOLD);
        if self.available.is_empty() {
            line(HOME_FIRST_ROW, "No app with a terminal view was found on this network.".to_string(), 9, 0);
        }
        for (i, app) in self.available.iter().enumerate() {
            let open = self.open.iter().any(|o| o == app);
            let mark = if i == self.home_selected { "▸" } else { " " };
            let text = format!("{mark} {}  {app:<14}{}", i + 1, if open { "open, live in the background" } else { "" });
            line(HOME_FIRST_ROW + i as u16, text, 0, if i == self.home_selected { term::style::BOLD } else { 0 });
        }
        let below = HOME_FIRST_ROW + self.available.len().max(1) as u16 + 1;
        let who = if self.user.is_empty() { "nobody is signed in".to_string() } else { format!("signed in as {}", self.user) };
        line(below, format!("Accounts: {who}"), 15, term::style::BOLD);
        term::Frame { cols, rows, runs, cursor: None, hits: None }
    }

    fn connection(&self) -> Connection {
        let Some((status, reason)) = self.front.as_ref().and_then(|app| self.states.get(app)) else { return Connection::Quiet };
        match status.as_str() {
            "live" => Connection::Live,
            "starting" => Connection::Connecting,
            "not live" => Connection::NotLive(reason.clone()),
            _ => Connection::Reconnecting(reason.clone()),
        }
    }

    /// The whole screen as it is now.
    pub fn grid(&self) -> Grid {
        if self.over {
            return screen::host_notice(self.size.0, self.size.1, &["clpsi: this session is over.".to_string(), String::new(), "The page goes on by itself.".to_string()]);
        }
        let home;
        let (name, frame, hint) = match &self.front {
            Some(app) => (app.as_str(), self.frames.get(app), self.hints.get(app).map(String::as_str).unwrap_or("")),
            None => {
                home = self.home();
                ("home", Some(&home), "↑↓ and Enter, or a number: open an app   s sign in   o sign out   q quit")
            }
        };
        // The way out is always said, and is always the client's.
        let leave = match (self.at_home(), &self.back) {
            (true, Some(back)) => format!("F1 back to {back}  Ctrl-C leaves"),
            (true, None) => "Ctrl-C leaves".to_string(),
            (false, _) => "Esc back  F1 or ^G home  Ctrl-C leaves".to_string(),
        };
        let connection = self.connection();
        let chrome = Chrome {
            app: name,
            user: &self.user,
            network: &self.network,
            connection: &connection,
            block: None,
            hint,
            notice: &self.notice,
            presenting: None,
            leave: &leave,
            question: self.question.as_ref().map(|(question, _)| question),
            selected: self.selected,
            typed: "",
        };
        screen::compose(self.size.0, self.size.1, &chrome, frame)
    }
}
