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
use crate::reflect::Reflect;
use crate::screen::{self, Chrome, Grid};
use psibase_client_plugin::envelope::{
    view_address, Envelope, CANCEL, ERROR, HOST, LOGIN, NEXT, OK, VAULT,
};
use psibase_client_plugin::live::{self, Live};
use psibase_client_plugin::term::{self, Key, Mouse};
use psibase_client_plugin::{failure, kind, CONTRACT_STREAMS};
use std::collections::{HashMap, HashSet, VecDeque};

/// The app that is the landing page.
pub const LANDING: &str = psibase_client_plugin::card::LANDING;

/// A running view: the page's number for the module, which start of it,
/// and the contract it was built for (its export `contract`, as the page
/// read it).
struct View {
    member: u32,
    instance: u64,
    dead: bool,
    contract: u32,
}

/// A request a view made of its app's plugin, by the number the page was
/// given for it.
struct Asked {
    app: String,
    instance: u64,
    /// The number the view gave it (0: a notification, answered to nobody).
    local: u64,
    method: String,
    /// A live query: answered again whenever what it reads changes, until
    /// it ends or the view lets go of it.
    live: bool,
}

/// Something the page must do. One flat record, so that it is plain JSON.
/// `c` says what:
/// - `load`: fetch and start `app`'s view and read its plugin's schema;
///   answered by [`Shell::loaded`] or [`Shell::failed`].
/// - `call`: `app`'s view asks its own app's plugin `method` with `args`
///   (JSON); answered by [`Shell::reply`] with `id`.
/// - `live`: `app`'s view opens a live query on its own app's plugin
///   (`args`: the query's bytes, hex); answered by [`Shell::live`] with
///   `id`, once for every answer, until [`Shell::live_end`].
/// - `live_stop`: nothing more of `app`'s live query `id` is wanted.
/// - `wake`: `app`'s view asked to be woken (`term.wake`): the page's one
///   timer for that view, in place of the one before, for `args`
///   milliseconds (a number); when it comes, [`Shell::tick`] with `app`
///   and `id`.
/// - `wake_stop`: `app`'s view waits for no wake any more.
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
    /// The chain's head, as the landing page's plugin last said it (see `event`).
    head: Option<u32>,
    esc_idle: u8,
    home_selected: usize,
    asked: HashMap<u32, Asked>,
    next_call: u32,
    /// The wake each view waits for (`term.wake`), by the page's number
    /// for it. One for a view.
    wakes: HashMap<String, u32>,
    next_wake: u32,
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
    pub fn new(
        user: &str,
        network: &str,
        chain: &str,
        accounts: Vec<String>,
        apps: Vec<String>,
        size: (u16, u16),
    ) -> Shell {
        let home = apps
            .iter()
            .any(|app| app == LANDING)
            .then(|| LANDING.to_string());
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
            head: None,
            esc_idle: 0,
            home_selected: 0,
            asked: HashMap::new(),
            next_call: 0,
            wakes: HashMap::new(),
            next_wake: 0,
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
                self.go_home(io);
                self.notice = format!("{app} has no view for a terminal");
            }
            None => self.go_home(io),
        }
    }

    /// What the page must do now; given once.
    pub fn take_cmds(&mut self) -> Vec<Cmd> {
        std::mem::take(&mut self.cmds)
    }

    fn cmd(&mut self, c: &str, id: u32, app: &str, method: &str, args: &str) {
        self.cmds.push(Cmd {
            c: c.to_string(),
            id,
            app: app.to_string(),
            method: method.to_string(),
            args: args.to_string(),
        });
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
        let line = |y: u16, text: String, fg: term::Color, style: u16| term::Run {
            x: 2,
            y,
            text,
            fg,
            bg: 0,
            style,
        };
        let mut runs = vec![line(1, title, term::indexed(11), term::style::BOLD)];
        for (n, text) in lines.iter().enumerate() {
            runs.push(line(3 + n as u16, text.clone(), term::COLOR_DEFAULT, 0));
        }
        runs.push(line(
            4 + lines.len() as u16,
            "F1 (or Esc twice): back.".to_string(),
            term::indexed(8),
            0,
        ));
        self.frames.insert(
            app.to_string(),
            term::Frame {
                cols,
                rows,
                runs,
                cursor: None,
                hits: None,
            },
        );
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

    /// The page started `app`'s view as `member`, a module of `contract`,
    /// and read its plugin's packed schema (what the plugin's `schema`
    /// export gave).
    pub fn loaded(
        &mut self,
        io: &mut dyn ViewIo,
        app: &str,
        member: u32,
        schema: &[u8],
        contract: u32,
    ) {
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
        self.views.insert(
            app.to_string(),
            View {
                member,
                instance,
                dead: false,
                contract,
            },
        );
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
        self.says(
            app,
            format!("{app} cannot be shown here"),
            &[
                why.to_string(),
                "Nothing of it was started. Your other apps are not affected.".to_string(),
            ],
        );
        let _ = io;
    }

    /// Delivers to a view and queues what it sends in turn; then routes.
    fn hand(&mut self, io: &mut dyn ViewIo, app: &str, envelope: Envelope) {
        let Some(view) = self.views.get_mut(app) else {
            return;
        };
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
                self.log
                    .push(format!("{} stopped: {error}", view_address(app)));
                self.let_go(|asked| asked.app == app);
                self.wake(app, 0);
                self.says(
                    app,
                    format!("{app} stopped"),
                    &[
                        format!("Its part for a terminal failed: {error}."),
                        "Your other apps are not affected. Load the page again to start it anew."
                            .to_string(),
                    ],
                );
            }
        }
        self.route(io);
    }

    /// A message to a view from the client itself (a key, a resize).
    fn notify(&mut self, io: &mut dyn ViewIo, app: &str, method: &str, body: Vec<u8>) {
        let Some(instance) = self.views.get(app).map(|view| view.instance) else {
            return;
        };
        // A key takes the view's pending wake back: what it waited for was typed.
        if method == "key" {
            self.wake(app, 0);
        }
        let envelope = Envelope {
            instance,
            from: HOST.to_string(),
            to: view_address(app),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(io, app, envelope);
    }

    /// Answers a view's request (`local`: the view's number for it).
    fn answer(
        &mut self,
        io: &mut dyn ViewIo,
        app: &str,
        instance: u64,
        local: u64,
        from: &str,
        result: Result<Vec<u8>, String>,
    ) {
        if local == 0 {
            return;
        }
        let (method, body) = match result {
            Ok(body) => (OK, body),
            Err(why) => (ERROR, psio::to_pssz(&why)),
        };
        let envelope = Envelope {
            instance,
            in_reply_to: Some(local),
            from: from.to_string(),
            to: view_address(app),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(io, app, envelope);
    }

    /// Forgets the requests `which` says. Those that are live queries are
    /// still open at the app's plugin: the page is told to stop each.
    fn let_go(&mut self, which: impl Fn(&Asked) -> bool) {
        let mut stopped = Vec::new();
        self.asked.retain(|id, asked| {
            if !which(asked) {
                return true;
            }
            if asked.live {
                stopped.push((*id, asked.app.clone()));
            }
            false
        });
        stopped.sort_unstable();
        for (id, app) in stopped {
            self.cmd("live_stop", id, &app, "", "");
        }
    }

    /// Routes what the views sent: a request to the view's own app's
    /// plugin leaves as a `call` for the page, or, a live query, as a
    /// `live`; a call about the screen is answered here; anything else is
    /// refused in the broker's words.
    fn route(&mut self, io: &mut dyn ViewIo) {
        while let Some((app, envelope)) = self.queue.pop_front() {
            // Only what the current start of the view says counts.
            let Some(instance) = self
                .views
                .get(&app)
                .filter(|view| !view.dead)
                .map(|view| view.instance)
            else {
                continue;
            };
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
                        self.let_go(|asked| {
                            asked.app == app && asked.instance == instance && asked.local == local
                        });
                    }
                    continue;
                }
                if let Some(result) = self.screen(
                    io,
                    &app,
                    instance,
                    envelope.request,
                    &envelope.method,
                    &envelope.body,
                ) {
                    self.answer(io, &app, instance, envelope.request, HOST, result);
                }
                continue;
            }
            // THE RULE, as the broker says it (rust/psibase_broker/src/broker.rs).
            if envelope.to == VAULT {
                self.answer(
                    io,
                    &app,
                    instance,
                    envelope.request,
                    HOST,
                    Err("the vault is not a module's to reach".to_string()),
                );
                continue;
            }
            if envelope.to != app {
                self.answer(
                    io,
                    &app,
                    instance,
                    envelope.request,
                    HOST,
                    Err("a view talks only to its own app's plugin".to_string()),
                );
                continue;
            }
            // A LIVE QUERY (`psibase_client_plugin::live`) is answered more
            // than once: it leaves as the query's bytes, which the page's
            // frame of the supervisor opens on the plugin as for any page.
            if envelope.method == live::METHOD {
                // (Asked as a notification, its answers would be nobody's.)
                if envelope.request == 0 {
                    continue;
                }
                let Ok((query,)) = psio::from_pssz::<(Vec<u8>,)>(&envelope.body) else {
                    let why = failure(kind::HOST, "a live query is asked with its bytes");
                    self.answer(io, &app, instance, envelope.request, HOST, Err(why));
                    continue;
                };
                self.next_call += 1;
                let id = self.next_call;
                self.asked.insert(
                    id,
                    Asked {
                        app: app.clone(),
                        instance,
                        local: envelope.request,
                        method: envelope.method.clone(),
                        live: true,
                    },
                );
                self.cmd("live", id, &app, "", &hex(&query));
                continue;
            }
            let args = match self
                .plugins
                .get(&app)
                .map(|plugin| plugin.request_json(&envelope.method, &envelope.body))
            {
                Some(Ok(args)) => args,
                Some(Err(error)) => {
                    self.answer(
                        io,
                        &app,
                        instance,
                        envelope.request,
                        &app,
                        Err(format!("{error:#}")),
                    );
                    continue;
                }
                None => continue,
            };
            self.next_call += 1;
            let id = self.next_call;
            self.asked.insert(
                id,
                Asked {
                    app: app.clone(),
                    instance,
                    local: envelope.request,
                    method: envelope.method.clone(),
                    live: false,
                },
            );
            self.cmd("call", id, &app, &envelope.method, &args);
        }
    }

    /// The answer to a `call`: `text` is the result as JSON, or, not `ok`,
    /// the failure's text as the plugin or the host said it.
    pub fn reply(&mut self, io: &mut dyn ViewIo, id: u32, ok: bool, text: &str) {
        if !self.asked.get(&id).is_some_and(|asked| !asked.live) {
            return;
        }
        let Some(asked) = self.asked.remove(&id) else {
            return;
        };
        let result = match ok {
            false => Err(text.to_string()),
            true => match self.plugins.get(&asked.app) {
                Some(plugin) => plugin
                    .result_body(&asked.method, text)
                    .map_err(|error| format!("host: {error:#}")),
                None => return,
            },
        };
        let app = asked.app.clone();
        self.answer(io, &app, asked.instance, asked.local, &app, result);
    }

    /// One answer of the live query `id`, as the supervisor's frame gave
    /// it. It goes to the view under the view's own number, packed as the
    /// plugin sent it, and the request stays open for the next.
    ///
    /// MORE THAN ONE ANSWER IS ONLY FOR A VIEW OF CONTRACT 2. To an older
    /// one the first is the refusal, in the words clpsi says it with
    /// (rust/clpsi/src/views.rs `take`), and the query is let go of.
    pub fn live(&mut self, io: &mut dyn ViewIo, id: u32, item: Live) {
        let Some(asked) = self.asked.get(&id).filter(|asked| asked.live) else {
            return;
        };
        let (app, instance, local) = (asked.app.clone(), asked.instance, asked.local);
        let Some(contract) = self.views.get(&app).map(|view| view.contract) else {
            return;
        };
        if contract < CONTRACT_STREAMS {
            let to = view_address(&app);
            let why = failure(
                kind::HOST,
                format!(
                    "{app} answers this more than once, which only a module of contract {CONTRACT_STREAMS} is answered: {to} is of contract {contract}"
                ),
            );
            self.let_go(|asked| {
                asked.app == app && asked.instance == instance && asked.local == local
            });
            return self.answer(io, &app, instance, local, HOST, Err(why));
        }
        let envelope = Envelope {
            instance,
            in_reply_to: Some(local),
            from: app.clone(),
            to: view_address(&app),
            method: NEXT.to_string(),
            body: psio::to_pssz(&item),
            ..Envelope::default()
        };
        self.hand(io, &app, envelope);
    }

    /// The live query `id` is over: its plugin ended it (`why`: none), or
    /// why, as the plugin or the host said it.
    pub fn live_end(&mut self, io: &mut dyn ViewIo, id: u32, why: Option<&str>) {
        if !self.asked.get(&id).is_some_and(|asked| asked.live) {
            return;
        }
        let Some(asked) = self.asked.remove(&id) else {
            return;
        };
        let result = match why {
            None => Ok(Vec::new()),
            Some(why) => Err(why.to_string()),
        };
        let app = asked.app.clone();
        self.answer(io, &app, asked.instance, asked.local, &app, result);
    }

    /// A VIEW'S ONE TIMER (`term.wake`), by clpsi's rules
    /// (rust/clpsi/src/driver.rs `Driver::wake`): a view has one pending
    /// wake; the next takes its place, and 0 takes it back; it is never
    /// sooner than `WAKE_SOONEST_MS` nor later than `WAKE_LATEST_MS`. The
    /// timer itself is the page's, set once for each asking: nothing here
    /// or there sets one again by itself.
    fn wake(&mut self, app: &str, ms: u32) {
        let had = self.wakes.remove(app).is_some();
        if ms == 0 {
            if had {
                self.cmd("wake_stop", 0, app, "", "");
            }
            return;
        }
        self.next_wake += 1;
        let id = self.next_wake;
        self.wakes.insert(app.to_string(), id);
        let ms = ms.clamp(term::WAKE_SOONEST_MS, term::WAKE_LATEST_MS);
        self.cmd("wake", id, app, "", &ms.to_string());
    }

    /// The page's timer for `app`'s wake `id` came. A TICK IS ONLY EVER
    /// THE ANSWER TO A WAKE: the view is told if that is still the wake
    /// it waits for, and from then it waits for none.
    pub fn tick(&mut self, io: &mut dyn ViewIo, app: &str, id: u32) {
        if self.wakes.get(app) != Some(&id) {
            return;
        }
        self.wakes.remove(app);
        self.notify(io, app, term::TICK, psio::to_pssz(&()));
    }

    /// An event `app`'s plugin emitted to its views: `json` is its
    /// arguments by name.
    pub fn event(&mut self, io: &mut dyn ViewIo, app: &str, name: &str, json: &str) {
        let body = match self
            .plugins
            .get(app)
            .map(|plugin| plugin.event_body(name, json))
        {
            Some(Ok(body)) => body,
            Some(Err(error)) => {
                self.log.push(format!("{app}: {error:#}"));
                return;
            }
            None => return,
        };
        // THE HEAD, for the title bar. clpsi reads it from its own event
        // socket; a page has none (the supervisor holds the one socket), so
        // this client takes it from the one plugin that says it to its
        // views: the landing page's (`www`: `head_changed(block, live)`).
        if app == LANDING && name == "head_changed" {
            if let Ok((block, live)) = psio::from_pssz::<(u32, bool)>(&body) {
                self.head = Some(block).filter(|block| live && *block > 0);
            }
        }
        // What an app in the background says the user would want to know.
        if name == "notice" && self.front.as_deref() != Some(app) {
            if let Ok((text,)) = psio::from_pssz::<(String,)>(&body) {
                self.notice = format!("{app}: {text}");
            }
        }
        let Some(instance) = self.views.get(app).map(|view| view.instance) else {
            return;
        };
        let envelope = Envelope {
            instance,
            from: app.to_string(),
            to: view_address(app),
            method: name.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(io, app, envelope);
    }

    /// The app's plugin asks for its own view, for a decision the app
    /// explains (`host::present`): it comes to the front and is told which.
    pub fn present(&mut self, io: &mut dyn ViewIo, app: &str, route: &str, request: &str) {
        if !self.views.contains_key(app) {
            return;
        }
        self.open(io, app);
        self.notify(
            io,
            app,
            "present",
            psio::to_pssz(&(route.to_string(), request.to_string())),
        );
    }

    /// What the supervisor's frame says of `app`'s plugin now. Another
    /// user than this session's: the session is over, the page starts again.
    pub fn state(&mut self, app: &str, status: &str, reason: &str, user: &str) {
        self.states
            .insert(app.to_string(), (status.to_string(), reason.to_string()));
        if user != self.user && !(status == "starting" && user.is_empty()) && !self.over {
            self.over = true;
            self.cmd("reload", 0, "", "", "");
        }
    }

    // ------------------------------------------- a view's calls to the client

    /// What a view asked of the client (`term::screen`). None: it is
    /// answered later (a file the user is choosing).
    fn screen(
        &mut self,
        io: &mut dyn ViewIo,
        app: &str,
        instance: u64,
        local: u64,
        method: &str,
        body: &[u8],
    ) -> Option<Result<Vec<u8>, String>> {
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
            "wake" => {
                if let Ok(a) = psio::from_pssz::<screen::wake>(body) {
                    self.wake(app, a.ms);
                }
            }
            // The bytes of a file of the user's. On a terminal the user
            // names it by a path; a page has no paths: the user chooses it
            // in the browser's own chooser, after the client's own question.
            "file" => {
                self.next_call += 1;
                let id = self.next_call;
                if !self.ask_for_files(app, id, false) {
                    return Some(Err("host: another question is open".to_string()));
                }
                self.files.insert(
                    id,
                    FileAsk {
                        app: app.to_string(),
                        instance,
                        local,
                    },
                );
                return None;
            }
            "identity" => {
                let identity = term::Identity {
                    user: self.user.clone(),
                    network: self.network.clone(),
                    accounts: self.accounts.clone(),
                };
                return Some(Ok(psio::to_pssz(&identity)));
            }
            "apps" => {
                let entries: Vec<term::AppEntry> = self
                    .available
                    .iter()
                    .map(|name| term::AppEntry {
                        name: name.clone(),
                        open: self.open.contains(name),
                    })
                    .collect();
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
                let then = psio::from_pssz::<screen::sign_in>(body)
                    .map(|a| a.then)
                    .unwrap_or_default();
                self.cmd("sign_in", 0, &then, "", "");
            }
            "switch_to" => {
                let to = psio::from_pssz::<screen::switch_to>(body)
                    .ok()
                    .map(|a| a.account)
                    .unwrap_or_default();
                if !self.accounts.contains(&to) {
                    return Some(Err(
                        "this browser has not been signed in to this app as that account"
                            .to_string(),
                    ));
                }
                self.cmd("switch", 0, &to, "", "");
            }
            "sign_out" => self.cmd("sign_out", 0, "", "", ""),
            _ => {
                return Some(Err(
                    "a view asks the host for nothing but its screen".to_string()
                ))
            }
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
        let what = if many {
            "files of yours"
        } else {
            "a file of yours"
        };
        let question = Question {
            app: app.to_string(),
            title: format!("{app} asks for {what}"),
            lines: vec![
                "You choose in your browser's own file chooser, or drop files here.".to_string(),
                "The app is given what you choose and nothing else: no path, no other file."
                    .to_string(),
            ],
            kind: QuestionKind::Ask {
                call: id as u64,
                choices: vec![
                    if many {
                        "Choose files"
                    } else {
                        "Choose a file"
                    }
                    .to_string(),
                    "Choose nothing".to_string(),
                ],
            },
        };
        self.selected = 0;
        self.question = Some((question, id));
        self.files_many = many;
        true
    }

    /// The question `id` was answered in the page itself (the user dropped
    /// files onto the terminal while it was open): it is closed, and
    /// nothing more is asked of the page for it.
    pub fn question_done(&mut self, id: u32) {
        if self.question.as_ref().is_some_and(|(_, open)| *open == id) {
            self.question = None;
            self.selected = 0;
        }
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
        let Some(ask) = self.drop_file(id) else {
            return;
        };
        let result = result.and_then(|bytes| match bytes.len() > term::MAX_FILE {
            true => Err(format!(
                "the file is larger than {} KiB",
                term::MAX_FILE / 1024
            )),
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
                "Down" | "Tab" => {
                    self.selected = (self.selected + 1).min(choices.saturating_sub(1))
                }
                code => {
                    if let Some(n) = code
                        .chars()
                        .next()
                        .and_then(|c| c.to_digit(10))
                        .filter(|n| *n >= 1 && *n as usize <= choices)
                    {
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
                        let nothing = self.front.as_deref() == Some(app.as_str())
                            && self.frames.get(&app).cloned() == before
                            && self.cmds.len() == cmds
                            && self.question.is_none();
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
            "Down" | "j" => {
                self.home_selected = (self.home_selected + 1).min(count.saturating_sub(1))
            }
            "Enter" => self.open_listed(io, self.home_selected),
            "s" => self.cmd("sign_in", 0, "", "", ""),
            "o" if !self.user.is_empty() => self.cmd("sign_out", 0, "", "", ""),
            code => {
                if let Some(n) = code
                    .chars()
                    .next()
                    .and_then(|c| c.to_digit(10))
                    .filter(|n| *n >= 1 && *n as usize <= count)
                {
                    self.open_listed(io, n as usize - 1);
                }
            }
        }
    }

    fn open_listed(&mut self, io: &mut dyn ViewIo, index: usize) {
        let Some(app) = self.available.get(index).cloned() else {
            return;
        };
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
                let (home, _, account) =
                    screen::bar_regions(&self.bar_name(), &self.user, &self.network);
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
                    "down" => self
                        .frames
                        .get(&app)
                        .and_then(|frame| frame.hit_at(x - vx, y - vy))
                        .map(str::to_string),
                    _ => None,
                };
                if let Some(code) = key {
                    return self.key(
                        io,
                        Key {
                            code,
                            ctrl: false,
                            alt: false,
                        },
                    );
                }
                let mouse = Mouse {
                    kind: kind.to_string(),
                    x: x - vx,
                    y: y - vy,
                };
                self.notify(io, &app, "mouse", psio::to_pssz(&(mouse,)));
            }
            None if kind == "down" => {
                if let Some(index) = (y - vy)
                    .checked_sub(HOME_FIRST_ROW)
                    .map(usize::from)
                    .filter(|i| *i < self.available.len())
                {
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
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| {
            runs.push(term::Run {
                x: 2,
                y,
                text,
                fg,
                bg: 0,
                style,
            })
        };
        line(1, "Your apps".to_string(), 15, term::style::BOLD);
        if self.available.is_empty() {
            line(
                HOME_FIRST_ROW,
                "No app with a terminal view was found on this network.".to_string(),
                9,
                0,
            );
        }
        for (i, app) in self.available.iter().enumerate() {
            let open = self.open.iter().any(|o| o == app);
            let mark = if i == self.home_selected { "▸" } else { " " };
            // (By the name a person reads, where the app has one: the one list, psibase_client_plugin::apps.)
            let name = psibase_client_plugin::apps::name_of(app);
            let text = format!(
                "{mark} {}  {name:<14}{}",
                i + 1,
                if open {
                    "open, live in the background"
                } else {
                    ""
                }
            );
            line(
                HOME_FIRST_ROW + i as u16,
                text,
                0,
                if i == self.home_selected {
                    term::style::BOLD
                } else {
                    0
                },
            );
        }
        let below = HOME_FIRST_ROW + self.available.len().max(1) as u16 + 1;
        let who = if self.user.is_empty() {
            "nobody is signed in".to_string()
        } else {
            format!("signed in as {}", self.user)
        };
        line(below, format!("Accounts: {who}"), 15, term::style::BOLD);
        term::Frame {
            cols,
            rows,
            runs,
            cursor: None,
            hits: None,
        }
    }

    fn connection(&self) -> Connection {
        // Nobody signed in: the supervisor's host follows nothing for a
        // visitor (the node gives its events to an account), so there is
        // nothing to say of a connection, and the bar says nothing.
        if self.user.is_empty() {
            return Connection::Quiet;
        }
        let Some((status, reason)) = self.front.as_ref().and_then(|app| self.states.get(app))
        else {
            return Connection::Quiet;
        };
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
            return screen::host_notice(
                self.size.0,
                self.size.1,
                &[
                    "clpsi: this session is over.".to_string(),
                    String::new(),
                    "The page goes on by itself.".to_string(),
                ],
            );
        }
        let home;
        let (name, frame, hint) = match &self.front {
            Some(app) => (
                app.as_str(),
                self.frames.get(app),
                self.hints.get(app).map(String::as_str).unwrap_or(""),
            ),
            None => {
                home = self.home();
                (
                    "home",
                    Some(&home),
                    "↑↓ and Enter, or a number: open an app   s sign in   o sign out   q quit",
                )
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
            block: self.head,
            hint,
            notice: &self.notice,
            presenting: None,
            leave: &leave,
            question: self.question.as_ref().map(|(question, _)| question),
            selected: self.selected,
            typed: "",
            // Nothing sent in the background is told here: Home tells it
            // (`crate::background`).
            told: None,
        };
        screen::compose(self.size.0, self.size.1, &chrome, frame)
    }
}

/// Bytes for a command's `args`, which is text.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use psio::pssz::schema_ir::SchemaBuilder;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The plugin the views of these tests talk to: its interface, for the schema.
    mod shop {
        psibase_client_plugin::interface! {
            pub trait Api = "shop" {
                fn list(first: u32) -> Vec<String>;
                fn buy(item: String);
                fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
            }
        }
        pub mod events {
            psibase_client_plugin::interface! {
                pub trait Api = "shop.events" {
                    fn notice(text: String);
                    fn changed(item: String);
                }
            }
        }
    }

    fn schema() -> Vec<u8> {
        let mut builder = SchemaBuilder::new();
        builder.insert_interface::<shop::api::Tag>().unwrap();
        builder.insert_argument_lists::<shop::api::Tag>().unwrap();
        builder
            .insert_interface::<shop::events::api::Tag>()
            .unwrap();
        builder
            .insert_argument_lists::<shop::events::api::Tag>()
            .unwrap();
        psio::to_pssz(&builder.finish())
    }

    /// Views that keep what they are delivered and send, with the next
    /// delivery, what they were told to. By the page's number for each.
    #[derive(Default)]
    struct Fakes {
        got: Vec<Vec<Envelope>>,
        next: Vec<Vec<Envelope>>,
        trap: Vec<bool>,
    }

    #[derive(Clone, Default)]
    struct Io(Rc<RefCell<Fakes>>);

    impl ViewIo for Io {
        fn deliver(&mut self, member: u32, envelope: &Envelope) -> Result<Vec<Envelope>, String> {
            let mut fakes = self.0.borrow_mut();
            let member = member as usize;
            if fakes.trap[member] {
                return Err("the module trapped".to_string());
            }
            fakes.got[member].push(envelope.clone());
            Ok(std::mem::take(&mut fakes.next[member]))
        }
    }

    impl Io {
        fn add(&self) -> u32 {
            let mut fakes = self.0.borrow_mut();
            fakes.got.push(Vec::new());
            fakes.next.push(Vec::new());
            fakes.trap.push(false);
            fakes.got.len() as u32 - 1
        }
        fn got(&self, member: u32) -> Vec<Envelope> {
            self.0.borrow().got[member as usize].clone()
        }
        fn instance(&self, member: u32) -> u64 {
            self.got(member)
                .iter()
                .find(|e| e.method == LOGIN)
                .map(|e| e.instance)
                .expect("it was started")
        }
        /// Sent with the next delivery to `member`.
        fn will_send(&self, member: u32, to: &str, request: u64, method: &str, body: Vec<u8>) {
            let envelope = Envelope {
                instance: self.instance(member),
                request,
                to: to.to_string(),
                method: method.to_string(),
                body,
                ..Envelope::default()
            };
            self.0.borrow_mut().next[member as usize].push(envelope);
        }
        fn replies(&self, member: u32, local: u64) -> Vec<(String, Vec<u8>)> {
            self.got(member)
                .into_iter()
                .filter(|e| e.in_reply_to == Some(local))
                .map(|e| (e.method, e.body))
                .collect()
        }
        fn heard(&self, member: u32, method: &str) -> Vec<Envelope> {
            self.got(member)
                .into_iter()
                .filter(|e| e.in_reply_to.is_none() && e.method == method)
                .collect()
        }
    }

    fn frame(text: &str) -> Vec<u8> {
        let frame = term::Frame {
            cols: 80,
            rows: 22,
            runs: vec![term::Run {
                x: 0,
                y: 0,
                text: text.to_string(),
                fg: 0,
                bg: 0,
                style: 0,
            }],
            cursor: None,
            hits: None,
        };
        psio::to_pssz(&(frame,))
    }

    fn key(code: &str) -> Key {
        Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        }
    }

    fn cmds(shell: &mut Shell) -> Vec<(String, String)> {
        shell
            .take_cmds()
            .into_iter()
            .map(|c| (c.c, if c.app.is_empty() { c.method } else { c.app }))
            .collect()
    }

    /// alice's terminal on a network whose landing page and shop have a
    /// view; both loaded. (io, shell, www's number, shop's number)
    fn opened() -> (Io, Shell, u32, u32) {
        opened_with(2)
    }

    /// The same, with shop's view a module of `contract`.
    fn opened_with(contract: u32) -> (Io, Shell, u32, u32) {
        let mut io = Io::default();
        let mut shell = Shell::new(
            "alice",
            "net.example",
            "c0ffee",
            vec!["alice".into(), "bob".into()],
            vec!["www".into(), "shop".into()],
            (80, 24),
        );
        shell.first(&mut io, None);
        assert_eq!(
            cmds(&mut shell),
            [("load".to_string(), "www".to_string())],
            "the landing page is asked for first"
        );
        let www = io.add();
        shell.loaded(&mut io, "www", www, &schema(), 2);
        shell.open(&mut io, "shop");
        assert_eq!(cmds(&mut shell), [("load".to_string(), "shop".to_string())]);
        assert!(
            shell.grid().to_text().contains("starting…"),
            "until its view is there, the frame says so"
        );
        let shop = io.add();
        shell.loaded(&mut io, "shop", shop, &schema(), contract);
        (io, shell, www, shop)
    }

    /// The view asks its own app's plugin a live query as its request
    /// `local`: the page's number for it.
    fn asks_live(io: &mut Io, shell: &mut Shell, shop: u32, local: u64, query: &[u8]) -> u32 {
        io.will_send(
            shop,
            "shop",
            local,
            "live",
            psio::to_pssz(&(query.to_vec(),)),
        );
        shell.key(io, key("x"));
        let out = shell.take_cmds();
        assert_eq!(out.len(), 1, "one thing for the page to do: {out:?}");
        assert_eq!(
            (
                out[0].c.as_str(),
                out[0].app.as_str(),
                out[0].method.as_str()
            ),
            ("live", "shop", ""),
            "a live query does not leave as a call"
        );
        assert_eq!(out[0].args, hex(query), "the query's bytes, as they are");
        out[0].id
    }

    /// The view asks the terminal to wake it in `ms` (it says so with its
    /// next delivery, which an event of its plugin's brings): what the
    /// page is told to do.
    fn asks_wake(io: &mut Io, shell: &mut Shell, shop: u32, ms: u32) -> Vec<Cmd> {
        io.will_send(shop, HOST, 0, "wake", psio::to_pssz(&(ms,)));
        shell.event(io, "shop", "changed", r#"{"item":"tea"}"#);
        shell.take_cmds()
    }

    fn ticks(io: &Io, member: u32) -> usize {
        io.heard(member, term::TICK).len()
    }

    fn told(cmds: &[Cmd]) -> Vec<(&str, &str, &str)> {
        cmds.iter()
            .map(|c| (c.c.as_str(), c.app.as_str(), c.args.as_str()))
            .collect()
    }

    fn item(block: u32, pending: bool, followed: bool, answer: &[u8]) -> Live {
        Live {
            block,
            pending,
            followed,
            answer: answer.to_vec(),
        }
    }

    #[test]
    fn a_view_is_started_with_its_login_and_told_its_region() {
        let (io, _shell, www, shop) = opened();
        let login = &io.got(shop)[0];
        assert_eq!(
            (
                login.method.as_str(),
                login.from.as_str(),
                login.to.as_str()
            ),
            (LOGIN, HOST, "shop/view")
        );
        assert_eq!(
            psio::from_pssz::<(String, String, String)>(&login.body).unwrap(),
            (
                "alice".to_string(),
                "shop".to_string(),
                "c0ffee".to_string()
            )
        );
        assert_ne!(io.instance(www), io.instance(shop));
        let resize = &io.heard(shop, "resize")[0];
        assert_eq!(
            psio::from_pssz::<(u16, u16)>(&resize.body).unwrap(),
            (80, 22),
            "the screen less clpsi's two bars"
        );
    }

    #[test]
    fn a_views_request_to_its_own_apps_plugin_leaves_as_json_and_is_answered_under_the_views_own_number(
    ) {
        let (mut io, mut shell, _www, shop) = opened();
        io.will_send(shop, "shop", 7, "list", psio::to_pssz(&(3u32,)));
        shell.key(&mut io, key("x"));
        let out = shell.take_cmds();
        assert_eq!(out.len(), 1);
        assert_eq!(
            (
                out[0].c.as_str(),
                out[0].app.as_str(),
                out[0].method.as_str(),
                out[0].args.as_str()
            ),
            ("call", "shop", "list", r#"{"first":3}"#)
        );
        shell.reply(&mut io, out[0].id, true, r#"["tea","cup"]"#);
        assert_eq!(
            io.replies(shop, 7),
            [(
                OK.to_string(),
                psio::to_pssz(&vec!["tea".to_string(), "cup".to_string()])
            )]
        );
        // Answered once: a second answer to the same number is nobody's.
        shell.reply(&mut io, out[0].id, true, r#"["x"]"#);
        assert_eq!(io.replies(shop, 7).len(), 1);
        // A failure is the plugin's own text, packed.
        io.will_send(shop, "shop", 8, "buy", psio::to_pssz(&("tea".to_string(),)));
        shell.key(&mut io, key("x"));
        let out = shell.take_cmds();
        shell.reply(&mut io, out[0].id, false, "declined: not today");
        assert_eq!(
            io.replies(shop, 8),
            [(
                ERROR.to_string(),
                psio::to_pssz(&"declined: not today".to_string())
            )]
        );
    }

    #[test]
    fn a_live_query_leaves_as_its_bytes_and_every_answer_comes_back_packed_under_the_views_own_number(
    ) {
        let (mut io, mut shell, _www, shop) = opened();
        let id = asks_live(&mut io, &mut shell, shop, 7, &[1, 2, 0xab]);
        let first = item(9, true, false, &[5, 6]);
        shell.live(&mut io, id, first.clone());
        assert_eq!(
            io.replies(shop, 7),
            [(NEXT.to_string(), psio::to_pssz(&first))]
        );
        // The request stays open: the next answer is the same request's.
        let second = item(10, false, true, &[7]);
        shell.live(&mut io, id, second.clone());
        assert_eq!(
            io.replies(shop, 7),
            [
                (NEXT.to_string(), psio::to_pssz(&first)),
                (NEXT.to_string(), psio::to_pssz(&second))
            ]
        );
        assert!(
            cmds(&mut shell).is_empty(),
            "an answer asks nothing of the page: the query is neither asked again nor stopped"
        );
        // Its plugin ended it: the end, with no answer in it; and then it is over.
        shell.live_end(&mut io, id, None);
        assert_eq!(io.replies(shop, 7).last(), Some(&(OK.to_string(), vec![])));
        shell.live(&mut io, id, item(11, false, true, &[8]));
        shell.live_end(&mut io, id, Some("plugin: again"));
        assert_eq!(io.replies(shop, 7).len(), 3, "nothing after its end");

        // One that ends with a failure: the plugin's or the host's own text, packed.
        let id = asks_live(&mut io, &mut shell, shop, 8, &[]);
        shell.live_end(&mut io, id, Some("not-signed-in: sign in first"));
        assert_eq!(
            io.replies(shop, 8),
            [(
                ERROR.to_string(),
                psio::to_pssz(&"not-signed-in: sign in first".to_string())
            )]
        );
    }

    #[test]
    fn a_live_query_that_nobody_could_hear_or_that_is_not_bytes_never_leaves() {
        let (mut io, mut shell, _www, shop) = opened();
        // Asked as a notification: its answers would have no number to come back under.
        io.will_send(shop, "shop", 0, "live", psio::to_pssz(&(vec![1u8],)));
        shell.key(&mut io, key("x"));
        assert!(cmds(&mut shell).is_empty());
        // Not one argument that is bytes.
        io.will_send(shop, "shop", 7, "live", vec![]);
        shell.key(&mut io, key("x"));
        assert!(cmds(&mut shell).is_empty());
        assert_eq!(
            io.replies(shop, 7),
            [(
                ERROR.to_string(),
                psio::to_pssz(&"host: a live query is asked with its bytes".to_string())
            )]
        );
    }

    #[test]
    fn a_view_of_contract_1_is_refused_the_first_answer_in_clpsis_words_and_the_query_is_stopped() {
        let (mut io, mut shell, _www, shop) = opened_with(1);
        let id = asks_live(&mut io, &mut shell, shop, 7, &[1]);
        shell.live(&mut io, id, item(9, false, true, &[5]));
        assert_eq!(
            io.replies(shop, 7),
            [(
                ERROR.to_string(),
                psio::to_pssz(
                    &"host: shop answers this more than once, which only a module of contract 2 is answered: shop/view is of contract 1"
                        .to_string()
                )
            )]
        );
        assert_eq!(
            cmds(&mut shell),
            [("live_stop".to_string(), "shop".to_string())]
        );
        // It was let go of: what the plugin had already sent is nobody's.
        shell.live(&mut io, id, item(10, false, true, &[6]));
        assert_eq!(io.replies(shop, 7).len(), 1);
    }

    #[test]
    fn a_live_query_the_view_lets_go_of_or_whose_view_stopped_is_stopped_at_the_page() {
        let (mut io, mut shell, _www, shop) = opened();
        let first = asks_live(&mut io, &mut shell, shop, 7, &[1]);
        let second = asks_live(&mut io, &mut shell, shop, 8, &[2]);
        io.will_send(shop, "shop", 9, "list", psio::to_pssz(&(3u32,)));
        shell.key(&mut io, key("x"));
        let call = shell.take_cmds()[0].id;

        // The view lets go of the first (its runtime's `cancel`, with its own number for it).
        io.will_send(shop, HOST, 0, CANCEL, psio::to_pssz(&7u64));
        shell.key(&mut io, key("x"));
        let out = shell.take_cmds();
        assert_eq!(
            out.iter()
                .map(|c| (c.c.as_str(), c.id, c.app.as_str()))
                .collect::<Vec<_>>(),
            [("live_stop", first, "shop")],
            "the one it let go of, and not the other"
        );
        shell.live(&mut io, first, item(9, false, true, &[5]));
        assert!(
            io.replies(shop, 7).is_empty(),
            "an answer on its way is nobody's"
        );

        // A call it lets go of is only forgotten: there is nothing to stop.
        io.will_send(shop, HOST, 0, CANCEL, psio::to_pssz(&9u64));
        shell.key(&mut io, key("x"));
        assert!(cmds(&mut shell).is_empty());
        shell.reply(&mut io, call, true, r#"["tea"]"#);
        assert!(io.replies(shop, 9).is_empty());

        // The view traps: what it still had open is stopped.
        io.0.borrow_mut().trap[shop as usize] = true;
        shell.key(&mut io, key("x"));
        let out = shell.take_cmds();
        assert_eq!(
            out.iter()
                .map(|c| (c.c.as_str(), c.id, c.app.as_str()))
                .collect::<Vec<_>>(),
            [("live_stop", second, "shop")]
        );
    }

    #[test]
    fn a_calls_answer_and_a_live_querys_are_not_taken_for_each_other() {
        let (mut io, mut shell, _www, shop) = opened();
        let live = asks_live(&mut io, &mut shell, shop, 7, &[1]);
        io.will_send(shop, "shop", 9, "list", psio::to_pssz(&(3u32,)));
        shell.key(&mut io, key("x"));
        let call = shell.take_cmds()[0].id;

        // A call's answer under the live query's number does not end it.
        shell.reply(&mut io, live, false, "plugin: no");
        assert!(io.replies(shop, 7).is_empty());
        let answer = item(9, false, true, &[5]);
        shell.live(&mut io, live, answer.clone());
        assert_eq!(
            io.replies(shop, 7),
            [(NEXT.to_string(), psio::to_pssz(&answer))]
        );

        // A live query's answer or end under the call's number is not the call's.
        shell.live(&mut io, call, item(9, false, true, &[5]));
        shell.live_end(&mut io, call, None);
        assert!(io.replies(shop, 9).is_empty());
        shell.reply(&mut io, call, true, r#"["tea"]"#);
        assert_eq!(
            io.replies(shop, 9),
            [(OK.to_string(), psio::to_pssz(&vec!["tea".to_string()]))]
        );
    }

    #[test]
    fn what_the_page_says_of_a_live_query_reaches_the_view_as_the_page_said_it() {
        use crate::input::{apply, In};
        let (mut io, mut shell, _www, shop) = opened();
        let id = asks_live(&mut io, &mut shell, shop, 7, &[1]);
        let said = |block, pending, followed, text: &str| In {
            t: "live".to_string(),
            id,
            block,
            pending,
            followed,
            text: text.to_string(),
            ..In::default()
        };
        apply(&mut shell, &mut io, said(9, true, false, "0506"));
        apply(&mut shell, &mut io, said(10, false, true, ""));
        assert_eq!(
            io.replies(shop, 7),
            [
                (
                    NEXT.to_string(),
                    psio::to_pssz(&item(9, true, false, &[5, 6]))
                ),
                (NEXT.to_string(), psio::to_pssz(&item(10, false, true, &[])))
            ]
        );
        let end = |id, ok, text: &str| In {
            t: "live_end".to_string(),
            id,
            ok,
            text: text.to_string(),
            ..In::default()
        };
        apply(&mut shell, &mut io, end(id, true, ""));
        assert_eq!(io.replies(shop, 7).last(), Some(&(OK.to_string(), vec![])));
        let id = asks_live(&mut io, &mut shell, shop, 8, &[2]);
        apply(&mut shell, &mut io, end(id, false, "plugin: no"));
        assert_eq!(
            io.replies(shop, 8),
            [(ERROR.to_string(), psio::to_pssz(&"plugin: no".to_string()))]
        );
    }

    #[test]
    fn the_contract_the_page_read_from_a_view_decides_whether_it_is_answered_more_than_once() {
        use crate::input::{apply, In};
        for (contract, first) in [(1, ERROR), (2, NEXT)] {
            let mut io = Io::default();
            let mut shell = Shell::new(
                "alice",
                "net.example",
                "c0ffee",
                vec!["alice".into()],
                vec!["www".into(), "shop".into()],
                (80, 24),
            );
            shell.first(&mut io, Some("shop"));
            assert_eq!(cmds(&mut shell), [("load".to_string(), "shop".to_string())]);
            let shop = io.add();
            let loaded = In {
                t: "loaded".to_string(),
                app: "shop".to_string(),
                member: shop,
                contract,
                text: hex(&schema()),
                ..In::default()
            };
            apply(&mut shell, &mut io, loaded);
            let id = asks_live(&mut io, &mut shell, shop, 7, &[1]);
            shell.live(&mut io, id, item(9, false, true, &[5]));
            assert_eq!(
                io.replies(shop, 7)
                    .iter()
                    .map(|(method, _)| method.as_str())
                    .collect::<Vec<_>>(),
                [first],
                "a view the page read as of contract {contract}"
            );
        }
    }

    #[test]
    fn a_view_is_woken_once_for_a_wake_it_asked_for_never_sooner_or_later_than_the_limits() {
        let (mut io, mut shell, www, shop) = opened();
        let out = asks_wake(&mut io, &mut shell, shop, 1000);
        assert_eq!(told(&out), [("wake", "shop", "1000")]);
        let id = out[0].id;
        shell.tick(&mut io, "shop", id);
        assert_eq!(ticks(&io, shop), 1);
        assert!(
            cmds(&mut shell).is_empty(),
            "a tick sets no timer: a view that wants another asks for it"
        );
        // A TICK ONLY ANSWERS A WAKE: the same one again is nothing, and
        // neither is one under a number no wake of this view has.
        shell.tick(&mut io, "shop", id);
        shell.tick(&mut io, "shop", id + 1);
        assert_eq!(ticks(&io, shop), 1);
        // The soonest and the latest, whatever a view asks for.
        let out = asks_wake(&mut io, &mut shell, shop, 1);
        assert_eq!(told(&out), [("wake", "shop", "50")]);
        let out = asks_wake(&mut io, &mut shell, shop, 3_600_000);
        assert_eq!(told(&out), [("wake", "shop", "60000")]);
        // A view's wake is its own: its number wakes no other.
        shell.tick(&mut io, "www", out[0].id);
        assert_eq!(ticks(&io, www), 0);
    }

    #[test]
    fn the_next_wake_takes_the_place_of_the_one_before_and_0_or_a_key_takes_it_back() {
        let (mut io, mut shell, _www, shop) = opened();
        let first = asks_wake(&mut io, &mut shell, shop, 1000)[0].id;
        let out = asks_wake(&mut io, &mut shell, shop, 2000);
        assert_eq!(
            told(&out),
            [("wake", "shop", "2000")],
            "the page's one timer for the view is set anew"
        );
        let second = out[0].id;
        shell.tick(&mut io, "shop", first);
        assert_eq!(ticks(&io, shop), 0, "the wake before is waited for no more");
        shell.tick(&mut io, "shop", second);
        assert_eq!(ticks(&io, shop), 1);

        // 0 takes it back; with none pending it is nothing.
        let third = asks_wake(&mut io, &mut shell, shop, 1000)[0].id;
        let out = asks_wake(&mut io, &mut shell, shop, 0);
        assert_eq!(told(&out), [("wake_stop", "shop", "")]);
        shell.tick(&mut io, "shop", third);
        assert_eq!(ticks(&io, shop), 1);
        assert!(asks_wake(&mut io, &mut shell, shop, 0).is_empty());

        // A key to the view takes it back: what it waited for was typed.
        let fourth = asks_wake(&mut io, &mut shell, shop, 1000)[0].id;
        shell.key(&mut io, key("x"));
        assert_eq!(told(&shell.take_cmds()), [("wake_stop", "shop", "")]);
        shell.tick(&mut io, "shop", fourth);
        assert_eq!(ticks(&io, shop), 1);

        // A key to another view is not this one's, and a view that is not
        // in front is woken all the same.
        let fifth = asks_wake(&mut io, &mut shell, shop, 1000)[0].id;
        shell.key(&mut io, key("F1"));
        shell.key(&mut io, key("j"));
        assert!(shell.take_cmds().is_empty());
        shell.tick(&mut io, "shop", fifth);
        assert_eq!(ticks(&io, shop), 2);
    }

    #[test]
    fn a_view_that_stopped_waits_for_no_wake_and_the_pages_timer_for_it_is_stopped() {
        let (mut io, mut shell, _www, shop) = opened();
        asks_wake(&mut io, &mut shell, shop, 1000);
        io.0.borrow_mut().trap[shop as usize] = true;
        shell.event(&mut io, "shop", "changed", r#"{"item":"tea"}"#);
        assert_eq!(told(&shell.take_cmds()), [("wake_stop", "shop", "")]);
    }

    #[test]
    fn the_pages_timer_reaches_the_view_as_its_tick() {
        use crate::input::{apply, In};
        let (mut io, mut shell, _www, shop) = opened();
        let id = asks_wake(&mut io, &mut shell, shop, 1000)[0].id;
        let came = In {
            t: "tick".to_string(),
            app: "shop".to_string(),
            id,
            ..In::default()
        };
        apply(&mut shell, &mut io, came);
        assert_eq!(ticks(&io, shop), 1);
    }

    #[test]
    fn what_is_not_a_views_to_ask_never_leaves_and_is_refused_in_the_brokers_words() {
        let (mut io, mut shell, _www, shop) = opened();
        io.will_send(shop, "tokens", 5, "balances", vec![]);
        io.will_send(shop, "vault", 6, "sign", vec![]);
        io.will_send(shop, "www", 9, "list", psio::to_pssz(&(1u32,)));
        io.will_send(shop, "shop", 10, "no_such", vec![]);
        io.will_send(shop, HOST, 11, "table_get", vec![]);
        shell.key(&mut io, key("x"));
        assert!(
            shell.take_cmds().is_empty(),
            "nothing was handed to the page"
        );
        let words = |local: u64| {
            let replies = io.replies(shop, local);
            assert_eq!(
                (replies.len(), replies[0].0.as_str()),
                (1, ERROR),
                "{local}"
            );
            psio::from_pssz::<String>(&replies[0].1).unwrap()
        };
        assert!(words(5).contains("a view talks only to its own app's plugin"));
        assert!(words(6).contains("the vault is not a module's to reach"));
        assert!(
            words(9).contains("a view talks only to its own app's plugin"),
            "another app that is open here too"
        );
        assert!(words(10).contains("no method"), "{}", words(10));
        assert!(words(11).contains("a view asks the host for nothing but its screen"));
    }

    #[test]
    fn a_plugins_event_goes_to_its_apps_view_packed_and_a_notice_of_an_app_behind_is_on_the_bar() {
        let (mut io, mut shell, www, shop) = opened();
        shell.event(&mut io, "shop", "changed", r#"{"item":"tea"}"#);
        let heard = io.heard(shop, "changed");
        assert_eq!(
            (heard.len(), heard[0].from.as_str(), heard[0].to.as_str()),
            (1, "shop", "shop/view")
        );
        assert_eq!(
            psio::from_pssz::<(String,)>(&heard[0].body).unwrap().0,
            "tea"
        );
        assert!(
            io.heard(www, "changed").is_empty(),
            "another app's view hears nothing of it"
        );
        // In front: no notice. Behind: said on clpsi's bar.
        shell.event(&mut io, "shop", "notice", r#"{"text":"bob bought tea"}"#);
        assert!(!shell.grid().to_text().contains("bob bought tea"));
        shell.key(&mut io, key("F1"));
        shell.event(&mut io, "shop", "notice", r#"{"text":"bob bought tea"}"#);
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .next()
            .unwrap()
            .contains("✉ shop: bob bought tea"));
        // The landing page's plugin says the head: the bar shows it, as clpsi's does.
        assert!(!shell.grid().to_text().lines().next().unwrap().contains('#'));
        // An event the schema does not know is not delivered.
        shell.event(&mut io, "shop", "invented", "{}");
        assert!(io.heard(shop, "invented").is_empty());
    }

    #[test]
    fn the_home_key_is_the_clients_and_esc_twice_leaves_a_view_that_does_nothing_with_it() {
        let (mut io, mut shell, www, shop) = opened();
        io.will_send(shop, HOST, 0, "frame", frame("the shop"));
        io.will_send(
            shop,
            HOST,
            0,
            "hint",
            psio::to_pssz(&("b buy".to_string(),)),
        );
        shell.key(&mut io, key("x"));
        let text = shell.grid().to_text();
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].contains("clpsi")
                && lines[0].contains("shop")
                && lines[0].contains("alice @ net.example"),
            "{}",
            lines[0]
        );
        assert_eq!(lines[1], "the shop");
        assert!(
            lines[23].contains("b buy")
                && lines[23].contains("Esc back  F1 or ^G home  Ctrl-C leaves"),
            "{}",
            lines[23]
        );
        // F1: home, and no view heard the key. F1 again: back.
        shell.key(&mut io, key("F1"));
        assert!(io.heard(shop, "key").len() == 1 && io.heard(www, "key").is_empty());
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .last()
            .unwrap()
            .contains("F1 back to shop"));
        shell.key(
            &mut io,
            Key {
                code: "g".into(),
                ctrl: true,
                alt: false,
            },
        );
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .next()
            .unwrap()
            .contains("shop"));
        // Esc is the view's; twice with nothing done, the client leaves it.
        shell.key(&mut io, key("Esc"));
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .next()
            .unwrap()
            .contains("shop"));
        shell.key(&mut io, key("Esc"));
        assert!(
            shell
                .grid()
                .to_text()
                .lines()
                .next()
                .unwrap()
                .contains("www"),
            "left for the landing page"
        );
        assert_eq!(io.heard(shop, "key").len(), 3, "the view was sent both");
    }

    #[test]
    fn a_press_on_what_a_view_declared_is_that_key_and_a_press_on_the_bar_is_the_clients() {
        let (mut io, mut shell, www, shop) = opened();
        let mut drawn = term::Frame {
            cols: 80,
            rows: 22,
            runs: vec![],
            cursor: None,
            hits: None,
        };
        drawn.hits = Some(vec![term::Hit {
            x: 0,
            y: 2,
            cols: 10,
            rows: 1,
            key: "row:7".to_string(),
        }]);
        io.will_send(shop, HOST, 0, "frame", psio::to_pssz(&(drawn,)));
        shell.key(&mut io, key("x"));
        // The view's region begins under the bar: its row 2 is the screen's row 3.
        shell.mouse(&mut io, "down", 4, 3);
        let keys: Vec<String> = io
            .heard(shop, "key")
            .iter()
            .map(|e| psio::from_pssz::<(Key,)>(&e.body).unwrap().0.code)
            .collect();
        assert_eq!(keys, ["x", "row:7"]);
        shell.mouse(&mut io, "down", 40, 10);
        assert_eq!(
            io.heard(shop, "mouse").len(),
            1,
            "anywhere else: a mouse message, in the view's own cells"
        );
        assert_eq!(
            psio::from_pssz::<(Mouse,)>(&io.heard(shop, "mouse")[0].body)
                .unwrap()
                .0,
            Mouse {
                kind: "down".into(),
                x: 40,
                y: 9
            }
        );
        // The bar: `clpsi` is the home key; the account asks for the sign-in.
        shell.mouse(&mut io, "down", 2, 0);
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .next()
            .unwrap()
            .contains("www"));
        assert!(io.heard(www, "mouse").is_empty() && io.heard(shop, "mouse").len() == 1);
        shell.take_cmds();
        let account = screen::bar_regions("www", "alice", "net.example").2.start + 2;
        shell.mouse(&mut io, "down", account, 0);
        assert_eq!(cmds(&mut shell), [("sign_in".to_string(), String::new())]);
    }

    #[test]
    fn the_clients_services_for_a_view_identity_apps_open_and_the_browsers_rounds() {
        let (mut io, mut shell, www, _shop) = opened();
        shell.key(&mut io, key("F1"));
        io.will_send(www, HOST, 1, "identity", vec![]);
        io.will_send(www, HOST, 2, "apps", vec![]);
        io.will_send(
            www,
            HOST,
            0,
            "open",
            psio::to_pssz(&("nothere".to_string(),)),
        );
        io.will_send(
            www,
            HOST,
            0,
            "sign_in",
            psio::to_pssz(&("shop".to_string(),)),
        );
        io.will_send(
            www,
            HOST,
            3,
            "switch_to",
            psio::to_pssz(&("mallory".to_string(),)),
        );
        io.will_send(
            www,
            HOST,
            0,
            "switch_to",
            psio::to_pssz(&("bob".to_string(),)),
        );
        io.will_send(www, HOST, 0, "sign_out", vec![]);
        shell.key(&mut io, key("x"));
        let identity: term::Identity = psio::from_pssz(&io.replies(www, 1)[0].1).unwrap();
        assert_eq!(
            identity,
            term::Identity {
                user: "alice".into(),
                network: "net.example".into(),
                accounts: vec!["alice".into(), "bob".into()]
            }
        );
        let apps: Vec<term::AppEntry> = psio::from_pssz(&io.replies(www, 2)[0].1).unwrap();
        assert_eq!(
            apps,
            [term::AppEntry {
                name: "shop".into(),
                open: true
            }],
            "the landing page is not one of its own cards"
        );
        assert!(
            shell
                .grid()
                .to_text()
                .contains("nothere has no view for a terminal"),
            "no silent fallback"
        );
        assert_eq!(
            io.replies(www, 3)[0].0,
            ERROR,
            "an account this browser was never entered as"
        );
        let done: Vec<(String, String)> = shell
            .take_cmds()
            .into_iter()
            .map(|c| (c.c, c.app))
            .collect();
        assert_eq!(
            done,
            [
                ("sign_in".to_string(), "shop".to_string()),
                ("switch".to_string(), "bob".to_string()),
                ("sign_out".to_string(), String::new())
            ]
        );
    }

    #[test]
    fn an_app_whose_view_cannot_be_had_is_said_so_where_it_would_be_and_the_way_home_stays() {
        let mut io = Io::default();
        let mut shell = Shell::new(
            "alice",
            "net.example",
            "c0ffee",
            vec![],
            vec!["www".into(), "shop".into()],
            (80, 24),
        );
        shell.first(&mut io, Some("shop"));
        assert_eq!(cmds(&mut shell), [("load".to_string(), "shop".to_string())]);
        shell.failed(&mut io, "shop", "shop has no view for a terminal");
        let text = shell.grid().to_text();
        assert!(
            text.contains("shop cannot be shown here")
                && text.contains("shop has no view for a terminal")
                && text.contains("F1 (or Esc twice): back."),
            "{text}"
        );
        shell.key(&mut io, key("F1"));
        assert_eq!(cmds(&mut shell), [("load".to_string(), "www".to_string())]);
        // An app that was never listed is not asked for at all.
        let mut other = Shell::new(
            "alice",
            "net.example",
            "c0ffee",
            vec![],
            vec!["www".into()],
            (80, 24),
        );
        other.first(&mut io, Some("evil"));
        assert_eq!(cmds(&mut other), [("load".to_string(), "www".to_string())]);
        assert!(other
            .grid()
            .to_text()
            .contains("evil has no view for a terminal"));
    }

    #[test]
    fn a_view_that_traps_is_stopped_and_said_and_the_others_go_on() {
        let (mut io, mut shell, www, shop) = opened();
        io.0.borrow_mut().trap[shop as usize] = true;
        shell.key(&mut io, key("x"));
        assert!(shell.grid().to_text().contains("shop stopped"));
        shell.event(&mut io, "shop", "changed", r#"{"item":"tea"}"#);
        shell.key(&mut io, key("F1"));
        shell.key(&mut io, key("j"));
        assert_eq!(io.heard(www, "key").len(), 1);
    }

    #[test]
    fn the_landing_pages_quit_and_ctrl_c_end_the_session_and_another_user_starts_the_page_again() {
        let (mut io, mut shell, www, _shop) = opened();
        shell.key(&mut io, key("F1"));
        io.will_send(www, HOST, 0, "quit", vec![]);
        shell.key(&mut io, key("q"));
        assert_eq!(cmds(&mut shell), [("quit".to_string(), String::new())]);
        let (mut io, mut shell, _, _) = opened();
        shell.key(
            &mut io,
            Key {
                code: "c".into(),
                ctrl: true,
                alt: false,
            },
        );
        assert_eq!(cmds(&mut shell), [("quit".to_string(), String::new())]);
        let (_io, mut shell, _, _) = opened();
        shell.state("shop", "starting", "", "");
        shell.state("shop", "live", "", "alice");
        assert!(shell.take_cmds().is_empty());
        assert!(shell
            .grid()
            .to_text()
            .lines()
            .next()
            .unwrap()
            .contains("● live"));
        shell.state("shop", "live", "", "bob");
        assert_eq!(cmds(&mut shell), [("reload".to_string(), String::new())]);
    }

    #[test]
    fn a_file_is_asked_for_by_the_clients_own_question_and_chosen_only_on_the_users_key() {
        let (mut io, mut shell, _www, shop) = opened();
        // A plugin's `pick_files`, by the page's number for it.
        assert!(shell.ask_for_files("shop", 900, true));
        let text = shell.grid().to_text();
        assert!(
            text.contains("clpsi asks, for the app shop")
                && text.contains("shop asks for files of yours")
                && text.contains("▶ 1. Choose files"),
            "{text}"
        );
        assert!(
            shell.grid().reserved_map().contains('#'),
            "in the client's own colour"
        );
        assert!(
            !shell.ask_for_files("shop", 901, true),
            "one question at a time"
        );
        // Keys go to the question and to no view while it is open.
        shell.key(&mut io, key("x"));
        assert_eq!(io.heard(shop, "key").len(), 0);
        assert!(
            shell.take_cmds().is_empty(),
            "no chooser before the user says so"
        );
        shell.key(&mut io, key("Enter"));
        let out = shell.take_cmds();
        assert_eq!(
            (out[0].c.as_str(), out[0].id, out[0].args.as_str()),
            ("choose", 900, "many")
        );
        // Files dropped onto the terminal while the question is open answer it: it closes, and no chooser is asked for.
        assert!(shell.ask_for_files("shop", 903, true));
        shell.question_done(999);
        assert!(
            shell
                .grid()
                .to_text()
                .contains("shop asks for files of yours"),
            "another number closes nothing"
        );
        shell.question_done(903);
        assert!(
            !shell
                .grid()
                .to_text()
                .contains("shop asks for files of yours")
                && shell.take_cmds().is_empty()
        );
        // Esc: nothing is chosen.
        assert!(shell.ask_for_files("shop", 902, false));
        shell.key(&mut io, key("Esc"));
        let out = shell.take_cmds();
        assert_eq!((out[0].c.as_str(), out[0].id), ("chosen_none", 902));
        // A view's own `term.file`: answered with the bytes of what the user chose, or a refusal.
        io.will_send(
            shop,
            HOST,
            4,
            "file",
            psio::to_pssz(&("/etc/passwd".to_string(),)),
        );
        shell.key(&mut io, key("x"));
        assert!(shell
            .grid()
            .to_text()
            .contains("shop asks for a file of yours"));
        shell.key(&mut io, key("Enter"));
        let out = shell.take_cmds();
        assert_eq!(
            (out[0].c.as_str(), out[0].args.as_str()),
            ("choose", "one"),
            "the path a view said is not read: the user chooses"
        );
        shell.file(&mut io, out[0].id, Ok(b"icon".to_vec()));
        assert_eq!(
            io.replies(shop, 4),
            [(OK.to_string(), psio::to_pssz(&b"icon".to_vec()))]
        );
    }
}
