//! An app on the terminal: its view in its region, clpsi's frame around it,
//! the keyboard and mouse to whoever they belong to.
//!
//! Interactive, on the real terminal with crossterm; or headless, for tests
//! and scripts: a list of keys in, the screen as text out.

use crate::driver::{Answer, Driver};
use crate::screen::{self, Chrome, Grid};
use crate::views::SeatId;
use anyhow::{anyhow, bail, Result};
use crossterm::event::{
    self as ct, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use psibase_client_plugin::term::{self, Key, Mouse};
use std::io::Write;
use std::time::{Duration, Instant};

/// How a run on the terminal ended.
pub enum Outcome {
    /// The user left.
    Quit,
    /// The user asked to be somebody else (`None`: nobody). One user per
    /// broker: the caller ends this session and starts another.
    Switch(Option<String>),
    /// Another process changed who is signed in on this home (the words
    /// say what happened): this session ends, the next is the home's.
    Follow(String),
    /// The broker process this terminal was attached to is gone, or did
    /// not take it (the words say which): the terminal may start another.
    Lost(String),
}

/// Where a terminal's session runs: in this process (a broker of its own:
/// `--private`, a guest, a second view), or in the user's broker process,
/// to which this one sends input and from which it gets frames.
pub enum Seat {
    /// The session and the driver it runs on: this process's own.
    Local(App, Driver),
    Remote(crate::brokerd::Remote),
}

impl Seat {
    /// A session in this process. `first`: the app to open at once; none:
    /// the home screen.
    pub fn local(
        mut driver: Driver,
        first: Option<&str>,
        available: Vec<String>,
        network: &str,
        size: (u16, u16),
    ) -> Result<Seat> {
        let mut app = App::new(&mut driver, 0, first.is_some(), available, network, size);
        app.first(&mut driver, first)?;
        Ok(Seat::Local(app, driver))
    }

    async fn step(&mut self, limit: Duration) -> bool {
        match self {
            Seat::Local(app, driver) => app.step(driver, limit).await,
            Seat::Remote(remote) => remote.step(limit).await,
        }
    }

    fn key(&mut self, key: Key) {
        match self {
            Seat::Local(app, driver) => app.key(driver, key),
            Seat::Remote(remote) => remote.key(key),
        }
    }

    fn mouse(&mut self, kind: &str, x: u16, y: u16) {
        match self {
            Seat::Local(app, driver) => app.mouse(driver, kind, x, y),
            Seat::Remote(remote) => remote.mouse(kind, x, y),
        }
    }

    fn resize(&mut self, size: (u16, u16)) {
        match self {
            Seat::Local(app, driver) => app.resize(driver, size),
            Seat::Remote(remote) => remote.resize(size),
        }
    }

    fn grid(&self) -> Grid {
        match self {
            Seat::Local(app, driver) => app.grid(driver),
            Seat::Remote(remote) => remote.grid(),
        }
    }

    /// How the session ended, once it has.
    fn over(&mut self) -> Option<Outcome> {
        match self {
            Seat::Local(app, driver) => app.over(driver).then(|| app.outcome(driver)),
            Seat::Remote(remote) => remote.outcome(),
        }
    }

    /// The user leaves (or a script is at its end): how that ends it.
    fn leave(&mut self) -> Outcome {
        match self {
            Seat::Local(app, driver) => app.outcome(driver),
            Seat::Remote(remote) => remote.outcome().unwrap_or_else(|| {
                remote.bye();
                Outcome::Quit
            }),
        }
    }

    /// Whether the broker process ended under this terminal.
    fn lost(&self) -> bool {
        matches!(self, Seat::Remote(remote) if remote.is_lost())
    }

    /// Waits until what the user did was acted on. In this process that is
    /// so when the call returns; a broker process says so with the frame
    /// it composed after the terminal's last record.
    async fn acted(&mut self) {
        if let Seat::Remote(remote) = self {
            remote.answered(Duration::from_secs(30)).await;
        }
    }
}

/// clpsi on the terminal: the apps that are open (their plugins and views
/// all live), the one in front, and clpsi's own frame around it. With no
/// app in front it shows its home: the apps there are, and who could sign
/// in.
///
/// It is ONE terminal's, and the driver it acts on is lent to it for each
/// thing it does: a clpsi with a broker of its own has one of each; a
/// broker process has one driver and a session per attached terminal.
pub struct App {
    /// Which of the driver's terminals this is.
    pub seat: SeatId,
    /// Whether a browser may be opened for this terminal's sign-in. None:
    /// as this process's environment says (a session in its own process).
    /// A broker process serves terminals that differ in it.
    pub headless: Option<bool>,
    /// What this terminal's sign-in came to, for the process that sits at
    /// it (the app to open next; a passphrase to keep, or to speak of):
    /// until that process is told, or acts on it.
    pub signed: Option<crate::signin::Signed>,
    /// The apps that have a terminal view: what the home screen lists.
    available: Vec<String>,
    /// The apps whose view was started.
    open: Vec<String>,
    /// The app in front; none: the home screen.
    front: Option<String>,
    /// Opened as `clpsi <app>`: when its view is done, so is clpsi.
    direct: bool,
    home_selected: usize,
    /// What an app in the background said last, and which app.
    notice: String,
    /// A view that is in front because its plugin asked for it, for a
    /// decision about its app's data that another app's call needs; and
    /// what was in front before.
    presenting: Option<(psibase_broker::Presentation, Option<String>)>,
    /// Requests whose presentation the user left undecided: not brought
    /// up again in this run (they wait in their app).
    left: std::collections::HashSet<(String, String)>,
    network: String,
    size: (u16, u16),
    selected: usize,
    typed: String,
    /// The landing page: the app whose view is "home" (the network's
    /// `www`), if this client can show it. Without one, clpsi's own list.
    home: Option<String>,
    /// The client's own sign-in screen, while it is shown.
    signin: Option<crate::signin::SignIn>,
    /// The client's own Settings page, while it is shown: over whatever
    /// else is ([`crate::settings::panel`]). Opened with `s` from clpsi's
    /// own list of apps and with F2 from its sign-in screen: from the
    /// client's own pages only, so that no key is taken from a view.
    settings: Option<crate::settings::panel::Panel<crate::settings::real::Here>>,
    /// The app the user came home from: the home key, pressed at home,
    /// goes back to it.
    back: Option<String>,
    /// How many Esc in a row the view in front did nothing with.
    esc_idle: u8,
    /// The sign-in screen was brought up once because the key was replaced.
    key_replaced_shown: bool,
    /// The home's session was changed by another process: what it is now,
    /// how this terminal goes on, and since when this is shown.
    moved: Option<(String, String, Instant)>,
    /// The client's own chooser of files, while a plugin's request for
    /// the user's files is the question open here (its number, and the
    /// chooser). See [`crate::files`].
    chooser: Option<(u64, crate::files::Picker)>,
}

impl App {
    /// The session, with nothing in front yet ([`App::first`] is next).
    /// Nothing here can fail: whoever holds the driver's plugins beyond one
    /// terminal (a broker process) has the driver back from
    /// [`App::leave`] when the first app does not open.
    /// `named`: an app was asked for by name (`clpsi <app>`).
    pub fn new(
        driver: &mut Driver,
        seat: SeatId,
        named: bool,
        available: Vec<String>,
        network: &str,
        size: (u16, u16),
    ) -> App {
        // The landing page is an app; the others are what it lists.
        let landing = psibase_client_plugin::card::LANDING;
        let home = available
            .iter()
            .any(|app| app == landing)
            .then(|| landing.to_string());
        let available: Vec<String> = available.into_iter().filter(|app| app != landing).collect();
        driver.terminal(seat).listed = available.clone();
        let direct = named && home.is_none();
        // A terminal is open: a view can be brought to the front.
        driver.terminal(seat).can_present = true;
        driver.check_key();
        App {
            seat,
            headless: None,
            signed: None,
            available,
            open: Vec::new(),
            front: None,
            direct,
            home_selected: 0,
            notice: String::new(),
            presenting: None,
            left: std::collections::HashSet::new(),
            network: network.to_string(),
            size,
            selected: 0,
            typed: String::new(),
            home,
            signin: None,
            settings: None,
            back: None,
            esc_idle: 0,
            key_replaced_shown: false,
            moved: None,
            chooser: None,
        }
    }

    /// What is in front to begin with: the app asked for, or the home
    /// screen. An app that does not open is the only failure, in words.
    pub fn first(&mut self, driver: &mut Driver, first: Option<&str>) -> Result<()> {
        match first {
            Some(service) => self.open(driver, service)?,
            None => self.go_home(driver),
        }
        Ok(())
    }

    /// Brings an app to the front, starting its client plugin and its view
    /// if this is the first time. What was in front stays live behind it.
    pub fn open(&mut self, driver: &mut Driver, service: &str) -> Result<()> {
        if !self.open.iter().any(|open| open == service) {
            let modules = (|| -> Result<_> {
                let plugin = match driver.broker.has(service) {
                    true => None,
                    false => Some(driver.apps.plugin(service)?.start()?),
                };
                Ok((plugin, driver.apps.view(service)?.start()?))
            })();
            let (plugin, view) = match modules {
                Ok(modules) => modules,
                Err(error) => {
                    let text = format!("{error:#}");
                    let Some(why) = [crate::wasm::BUILT_FOR_NEWER, crate::wasm::BUILT_FOR_OLDER]
                        .into_iter()
                        .find(|why| text.contains(why))
                    else {
                        return Err(error);
                    };
                    // A module of a contract this client does not run: the
                    // app is not started, and where it would have been
                    // shown the client says so, in its own words. Every
                    // other app keeps working; the way home is the client's.
                    let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                    let line = |y: u16, text: String, fg: term::Color, style: u16| term::Run {
                        x: 2,
                        y,
                        text,
                        fg,
                        bg: 0,
                        style,
                    };
                    let runs = vec![
                        line(
                            1,
                            format!("{service} cannot be shown here"),
                            term::indexed(11),
                            term::style::BOLD,
                        ),
                        line(
                            3,
                            format!(
                                "This app's part for a terminal does not fit this clpsi: {why}."
                            ),
                            term::COLOR_DEFAULT,
                            0,
                        ),
                        line(
                            4,
                            "Nothing of it was started. Your other apps are not affected."
                                .to_string(),
                            term::COLOR_DEFAULT,
                            0,
                        ),
                        line(
                            6,
                            "F1 (or Esc twice): back.".to_string(),
                            term::indexed(8),
                            0,
                        ),
                    ];
                    driver.terminal(self.seat).frames.insert(
                        service.to_string(),
                        term::Frame {
                            cols,
                            rows,
                            runs,
                            cursor: None,
                            hits: None,
                        },
                    );
                    driver
                        .terminal(self.seat)
                        .hints
                        .insert(service.to_string(), String::new());
                    self.front = Some(service.to_string());
                    self.notice.clear();
                    return Ok(());
                }
            };
            if let Some(plugin) = plugin {
                driver.broker.add_plugin(service, Box::new(plugin));
            }
            // (What its plugin tells its views is also clpsi's to hear: a
            // notice is shown on the frame while the app is in the background.)
            driver.open_view(self.seat, service, Box::new(view));
            self.open.push(service.to_string());
            driver.terminal(self.seat).open_apps = self.open.clone();
        }
        self.front = Some(service.to_string());
        self.notice.clear();
        let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
        driver.tell_view(self.seat, service, "resize", psio::to_pssz(&(cols, rows)));
        self.settle(driver);
        Ok(())
    }

    /// Back to the landing page (the app that is home), or to clpsi's own
    /// list where the network has none this client can show.
    fn go_home(&mut self, driver: &mut Driver) {
        self.front = None;
        if let Some(home) = self.home.clone() {
            if let Err(error) = self.open(driver, &home) {
                self.notice = format!("{home} could not be opened: {error:#}");
                self.home = None;
            }
        }
    }

    /// Whether the landing page (or clpsi's own list) is in front.
    fn at_home(&self) -> bool {
        self.front.is_none() || self.front == self.home
    }

    /// The home key (F1, Ctrl-G, a press on the bar's `clpsi`): from an
    /// app to the landing page; from the landing page back to the app the
    /// user came from. It is the client's: no view is sent it, so no view
    /// can take the way home away.
    fn toggle_home(&mut self, driver: &mut Driver) {
        self.esc_idle = 0;
        if self.at_home() {
            if let Some(back) = self.back.take() {
                if let Err(error) = self.open(driver, &back) {
                    self.notice = format!("{back} could not be opened: {error:#}");
                }
            }
        } else {
            self.back = self.front.clone();
            self.go_home(driver);
        }
    }

    /// The app whose view is in front.
    fn view(&self) -> Option<String> {
        self.front.clone()
    }

    /// Carries messages, then hears what plugins told their views: a
    /// `notice(text)` from an app that is not in front goes on the frame.
    /// How this session ended, for whoever started it.
    pub fn outcome(&mut self, driver: &mut Driver) -> Outcome {
        // (This process sits at the terminal: what its sign-in came to is
        // this process's to act on.)
        if let Some(signed) = self.signed.take() {
            signed.for_this_process();
        }
        let terminal = driver.terminal(self.seat);
        match (terminal.followed.take(), terminal.switch.take()) {
            (Some(why), _) => Outcome::Follow(why),
            (None, Some(to)) => Outcome::Switch(to),
            (None, None) => Outcome::Quit,
        }
    }

    /// For a broker process: the key whose kept passphrase THIS terminal
    /// is to be asked for now (its person chose that account on the
    /// sign-in screen, and its key is locked). Once for each asking.
    pub fn wants_key(&mut self) -> Option<String> {
        self.signin.as_mut().and_then(|signin| signin.wanted())
    }

    /// This terminal's answer to that: what it keeps for the key `name`.
    /// It goes to this terminal's sign-in screen and to no other's.
    pub fn lent(&mut self, driver: &Driver, name: &str, passphrases: &[String]) {
        if let Some(signin) = self.signin.as_mut() {
            signin.lent(name, passphrases, driver.vault());
        }
    }

    /// For tests: this terminal's sign-in screen comes up as it does when
    /// a view asks for it, without the vault being asked for its keys.
    #[cfg(test)]
    pub fn show_sign_in(&mut self, driver: &Driver) {
        self.signin = Some(self.sign_in_screen(driver, Vec::new(), ""));
    }

    /// For tests: whether this terminal's sign-in screen shows the link.
    #[cfg(test)]
    pub fn waits_for_the_browser(&self) -> bool {
        self.signin
            .as_ref()
            .is_some_and(|signin| signin.waits_for_the_browser())
    }

    /// Whether this terminal's session is over (see [`App::outcome`]).
    pub fn over(&self, driver: &Driver) -> bool {
        driver.term(self.seat).quit
    }

    /// The terminal has gone and the driver goes on without it (a broker
    /// process): a presentation it was shown is over, undecided, and what
    /// was the terminal's in the driver is dropped.
    pub fn leave(mut self, driver: &mut Driver) {
        self.leave_presentation(driver);
        driver.detach(self.seat);
    }

    /// The home's session was changed by another process (`what`), and
    /// how this terminal would go on: shown on the whole screen until the
    /// person at it says so.
    pub fn moved(&mut self, what: String, how: String) {
        if self.moved.is_none() {
            self.moved = Some((what, how, Instant::now()));
        }
    }

    /// The client's sign-in screen for THIS terminal: with what its person
    /// gave beforehand, what it keeps or lent, and its own word on whether
    /// a browser is opened from it (`headless`, from its hello; never a
    /// variable of the process, which every terminal would share).
    fn sign_in_screen(
        &self,
        driver: &Driver,
        accounts: Vec<String>,
        then: &str,
    ) -> crate::signin::SignIn {
        let terminal = driver.term(self.seat);
        crate::signin::SignIn::new(&driver.user, accounts, then)
            .given(terminal.passphrase.clone())
            .keeping(terminal.kept.clone())
            .opening(self.headless.map(|headless| !headless))
            .at(&driver.root_authority())
            .on(&self.network, &driver.chain)
    }

    /// The chooser of files is there exactly while a request for the
    /// user's files is the question open on this terminal.
    fn sync_chooser(&mut self, driver: &Driver) {
        use crate::driver::QuestionKind;
        use crate::files::{Mode, Picker};
        let Some(question) = driver
            .question(self.seat)
            .filter(|question| question.is_chooser())
        else {
            self.chooser = None;
            return;
        };
        if self
            .chooser
            .as_ref()
            .is_some_and(|(call, _)| *call == question.call())
        {
            return;
        }
        let start = driver
            .term(self.seat)
            .cwd
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_default();
        let picker = match &question.kind {
            QuestionKind::Pick { options, .. } => Picker::new(
                Mode::Open {
                    files: options.files,
                    folders: options.folders,
                    multiple: options.multiple,
                },
                &options.title,
                &start,
                "",
            ),
            QuestionKind::Save { name, .. } => Picker::new(Mode::Save, "", &start, name),
            _ => return,
        };
        self.chooser = Some((question.call(), picker));
    }

    /// A key while the chooser of files is shown: it is the chooser's.
    fn chooser_key(&mut self, driver: &mut Driver, key: &Key) {
        self.sync_chooser(driver);
        let Some((_, picker)) = self.chooser.as_mut() else {
            return;
        };
        let answer = match picker.key(key) {
            crate::files::Step::Stay => return,
            crate::files::Step::Cancel => Answer::Dismiss,
            crate::files::Step::Done(paths) => Answer::Files(paths, picker.hidden),
        };
        // The next chooser of this terminal opens where this one was.
        driver.terminal(self.seat).cwd = Some(picker.dir.clone());
        self.chooser = None;
        driver.answer(self.seat, answer);
        self.settle(driver);
    }

    pub fn settle(&mut self, driver: &mut Driver) {
        driver.settle();
        self.sync_chooser(driver);
        for message in driver.heard(self.seat) {
            if message.in_reply_to.is_some() || message.method != "notice" {
                continue;
            }
            let app = psibase_client_plugin::envelope::app_of(&message.from).to_string();
            if self.front.as_deref() == Some(app.as_str()) {
                continue;
            }
            if let Ok((text,)) = psio::from_pssz::<(String,)>(&message.body) {
                self.notice = format!("{app}: {text}");
            }
        }
        // A view asked the client to open an app, or for the sign-in screen.
        if let Some(app) = driver.terminal(self.seat).open_request.take() {
            let known = driver.term(self.seat).listed.contains(&app)
                || self.home.as_deref() == Some(app.as_str());
            if !known {
                self.notice = format!("{app} has no view for a terminal");
            } else if let Err(error) = self.open(driver, &app) {
                self.notice = format!("{app} could not be opened: {error:#}");
                self.go_home(driver);
            }
        }
        if let Some(then) = driver.terminal(self.seat).sign_in_request.take() {
            let signin = self.sign_in_screen(driver, driver.accounts(), &then);
            self.signin = Some(signin);
        }
        // The account's key was replaced: said on the frame, and the
        // client's sign-in screen comes up for signing in again.
        if std::mem::take(&mut driver.terminal(self.seat).key_replaced)
            && self.signin.is_none()
            && !self.key_replaced_shown
        {
            self.key_replaced_shown = true;
            self.notice = format!("{}'s key was replaced: sign in again", driver.user);
            let signin = self.sign_in_screen(driver, driver.accounts(), "").again();
            self.signin = Some(signin);
        }
        // A module changed on the network. Its plugin was started again by
        // the driver; the view is started again here, so that it reads
        // everything anew (and is itself the new one, if it changed).
        while let Some((app, plugin)) = driver.terminal(self.seat).restarted.pop_front() {
            if !self.open.iter().any(|open| *open == app) {
                continue;
            }
            match driver.apps.view(&app).and_then(|code| code.start()) {
                Ok(view) => {
                    driver.open_view(self.seat, &app, Box::new(view));
                    let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                    driver.tell_view(self.seat, &app, "resize", psio::to_pssz(&(cols, rows)));
                    driver.settle();
                    self.notice = format!(
                        "{app} was updated on the network: {} started again",
                        if plugin { "it was" } else { "its view was" }
                    );
                }
                Err(error) => {
                    self.notice =
                        format!("{app} was updated, and its view does not start: {error:#}")
                }
            }
        }
        // A plugin asked for its own app's view, for a decision: the view
        // comes to the front and is told which request; clpsi's frame
        // says who asked. Input goes to that view: the decision is its
        // app's to explain and to take.
        while let Some(presentation) = driver.terminal(self.seat).presentations.pop_front() {
            let already = self.presenting.as_ref().map_or(false, |(p, _)| {
                p.app == presentation.app && p.request == presentation.request
            });
            if already {
                continue;
            }
            if self
                .left
                .contains(&(presentation.app.clone(), presentation.request.clone()))
            {
                // The user walked away from this one: it waits in its app.
                driver
                    .broker
                    .presentation_undecided(&presentation.app, &presentation.request);
                driver.settle();
                continue;
            }
            // One at a time: an earlier one that was not decided is over.
            self.leave_presentation(driver);
            let back = self.front.clone();
            match self.open(driver, &presentation.app) {
                Ok(()) => {
                    let body =
                        psio::to_pssz(&(presentation.route.clone(), presentation.request.clone()));
                    driver.tell_view(self.seat, &presentation.app, "present", body);
                    self.presenting = Some((presentation, back));
                    driver.settle();
                }
                Err(error) => {
                    crate::dev_log(&format!(
                        "{} could not be presented: {error:#}",
                        presentation.app
                    ));
                    self.front = back;
                    driver
                        .broker
                        .presentation_undecided(&presentation.app, &presentation.request);
                    driver.settle();
                }
            }
        }
        // The decision is made: back to where the user was.
        while let Some(done) = driver.terminal(self.seat).dismissed.pop_front() {
            if self.presenting.as_ref().map_or(false, |(p, _)| {
                p.app == done.app && p.request == done.request
            }) {
                let (_, back) = self.presenting.take().unwrap();
                self.front = back;
            }
        }
        // A view said it is done: back to the home screen, or out.
        if let Some(done) = driver.terminal(self.seat).view_done.take() {
            if self
                .presenting
                .as_ref()
                .map_or(false, |(p, _)| p.app == done)
            {
                // The user left the presented view without deciding.
                self.leave_presentation(driver);
            } else if self.direct || self.home.as_deref() == Some(done.as_str()) {
                // The app clpsi was started for, or the landing page: out.
                driver.terminal(self.seat).quit = true;
            } else if self.front.as_deref() == Some(done.as_str()) {
                // Left with Esc: the home key, at home, goes back to it.
                self.back = Some(done);
                self.go_home(driver);
            }
        }
    }

    /// The user left a presented view without deciding (or another one
    /// takes its place): back to where they were. The caller that needed
    /// the decision is answered with the plugin's refusal as it was (the
    /// user has to decide); nothing is delivered to the plugin again, and
    /// the request stays on its record.
    fn leave_presentation(&mut self, driver: &mut Driver) {
        if let Some((presentation, back)) = self.presenting.take() {
            self.front = back;
            self.left
                .insert((presentation.app.clone(), presentation.request.clone()));
            driver
                .broker
                .presentation_undecided(&presentation.app, &presentation.request);
            driver.settle();
        }
    }

    /// One step of a session that has the driver to itself.
    pub async fn step(&mut self, driver: &mut Driver, limit: Duration) -> bool {
        // Another terminal signed out, or in as somebody: said on the
        // whole screen, in clpsi's own colour; the user says when to go on.
        if self.moved.is_none() && !self.over(driver) {
            if let Some((what, how)) = driver.session_moved() {
                self.moved(what, how);
                return true;
            }
        }
        // (No step waits longer than the home's session is looked at
        // again, however quiet the node and the user are.)
        let handled = driver.step(limit.min(Duration::from_secs(1))).await;
        self.after(driver).await || handled
    }

    /// What this terminal does after the driver stepped (a broker process
    /// steps its one driver once and then lets each terminal act): it
    /// acts on what came up for it, and its sign-in screen goes on.
    pub async fn after(&mut self, driver: &mut Driver) -> bool {
        self.settle(driver);
        // What the browser brought to the sign-in screen, and its countdown.
        let mut handled = false;
        if let Some(signin) = self.signin.as_mut() {
            handled |= signin.poll(driver.vault());
        }
        // The sign-in screen has something to ask the node.
        if let Some(attempt) = self
            .signin
            .as_mut()
            .and_then(|signin| signin.attempt.take())
        {
            let result = driver.try_sign_in(&attempt.account, &attempt.key).await;
            if let Some(signin) = self.signin.as_mut() {
                match result {
                    Ok(()) => {
                        // What it came to is this terminal's: its own
                        // process acts on it once the session is over.
                        self.signed = Some(signin.succeeded());
                        // One user per broker: this session ends, the next is theirs.
                        let terminal = driver.terminal(self.seat);
                        terminal.switch = Some(Some(attempt.account));
                        terminal.quit = true;
                    }
                    Err(error) => signin.failed(format!("{error:#}"), driver.vault()),
                }
            }
            return true;
        }
        handled
    }

    pub fn resize(&mut self, driver: &mut Driver, size: (u16, u16)) {
        if size == self.size {
            return;
        }
        self.size = size;
        let (_, _, cols, rows) = screen::view_region(size.0, size.1);
        for service in self.open.clone() {
            driver.tell_view(self.seat, &service, "resize", psio::to_pssz(&(cols, rows)));
        }
        self.settle(driver);
    }

    /// A key: to the open question if there is one, and to nobody else then;
    /// clpsi's own (F1: the home screen); otherwise to the view in front.
    pub fn key(&mut self, driver: &mut Driver, key: Key) {
        // The home's session changed elsewhere: nothing typed here goes to
        // a view, a question or a command any more (it was meant for the
        // session that is over). Enter goes on, and not a key that was
        // already on its way when the notice came.
        if let Some((what, _, since)) = &self.moved {
            if key.code == "Enter" && since.elapsed() >= Duration::from_millis(700) {
                let terminal = driver.terminal(self.seat);
                terminal.followed = Some(what.clone());
                terminal.quit = true;
            }
            return;
        }
        let Some(question) = driver.question(self.seat) else {
            // The client's own Settings page takes every key while shown
            // (the home key leaves it).
            if let Some(settings) = self.settings.as_mut() {
                use crate::settings::panel::Step;
                let home_key = key.code == "F1" || (key.ctrl && key.code.eq_ignore_ascii_case("g"));
                match if home_key {
                    Step::Leave
                } else {
                    settings.key(&key)
                } {
                    Step::Stay => {}
                    Step::Leave => self.settings = None,
                    // (As `o` on clpsi's own list: this terminal's way of signing out.)
                    Step::SignOut => {
                        self.settings = None;
                        if !driver.user.is_empty() {
                            driver.terminal(self.seat).switch = Some(None);
                            driver.terminal(self.seat).quit = true;
                        }
                    }
                }
                return;
            }
            // The client's own sign-in screen takes every key while shown
            // (but F2: the client's Settings).
            if self.signin.is_some() && key.code == "F2" {
                self.open_settings(driver);
                return;
            }
            if let Some(signin) = self.signin.as_mut() {
                if let crate::signin::Step::Leave = signin.key(&key, driver.vault()) {
                    self.signin = None;
                }
                return;
            }
            // The client's own keys: F1 and Ctrl-G. Never sent to a view.
            let home_key = key.code == "F1" || (key.ctrl && key.code.eq_ignore_ascii_case("g"));
            if home_key && self.presenting.is_some() {
                // Out of the presented view, undecided.
                self.leave_presentation(driver);
                self.settle(driver);
                return;
            }
            if home_key {
                if !self.direct {
                    self.toggle_home(driver);
                }
                return;
            }
            match self.view() {
                Some(view) => {
                    // Esc is the view's: back one level, and at its top
                    // level it leaves (the contract). A view that does
                    // nothing with it twice in a row is left by the client:
                    // no view can keep the user in.
                    let app = self.front.clone().unwrap_or_default();
                    let before = (key.code == "Esc")
                        .then(|| driver.term(self.seat).frames.get(&app).cloned());
                    driver.tell_view(self.seat, &view, "key", psio::to_pssz(&(key,)));
                    self.settle(driver);
                    match before {
                        Some(before) => {
                            let nothing = self.front.as_deref() == Some(app.as_str())
                                && driver.term(self.seat).frames.get(&app).cloned() == before
                                && self.signin.is_none()
                                && driver.question(self.seat).is_none()
                                && !driver.term(self.seat).quit;
                            self.esc_idle = if nothing { self.esc_idle + 1 } else { 0 };
                            if self.esc_idle >= 2
                                && !self.direct
                                && !self.at_home()
                                && self.presenting.is_none()
                            {
                                self.toggle_home(driver);
                            }
                        }
                        None => self.esc_idle = 0,
                    }
                }
                None => self.home_key(driver, &key),
            }
            return;
        };
        if question.is_chooser() {
            return self.chooser_key(driver, &key);
        }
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
                if let Some(n) = code
                    .chars()
                    .next()
                    .and_then(|c| c.to_digit(10))
                    .filter(|n| *n >= 1 && *n as usize <= choices)
                {
                    self.selected = n as usize - 1;
                }
                None
            }
            _ => None,
        };
        if let Some(answer) = answer {
            self.selected = 0;
            self.typed.clear();
            driver.answer(self.seat, answer);
            self.settle(driver);
        }
    }

    /// Brings up the client's own Settings page, for the driver's home.
    fn open_settings(&mut self, driver: &Driver) {
        let colour = std::env::var_os("NO_COLOR").is_none_or(|no| no.is_empty());
        let hooks = crate::settings::real::Real::here(driver.home());
        self.settings = Some(crate::settings::panel::Panel::new(hooks, colour));
    }

    /// The home screen's keys: `s`: Settings; an app by its row or its number; `u`: the
    /// next account of the vault; `o`: sign out; `q`: leave.
    fn home_key(&mut self, driver: &mut Driver, key: &Key) {
        let count = self.available.len();
        match key.code.as_str() {
            "q" => driver.terminal(self.seat).quit = true,
            "s" => self.open_settings(driver),
            "Up" | "k" => self.home_selected = self.home_selected.saturating_sub(1),
            "Down" | "j" => {
                self.home_selected = (self.home_selected + 1).min(count.saturating_sub(1))
            }
            "Enter" => self.open_listed(driver, self.home_selected),
            "u" => {
                let accounts = driver.accounts();
                if let Some(next) = next_account(&accounts, &driver.user) {
                    driver.terminal(self.seat).switch = Some(Some(next));
                    driver.terminal(self.seat).quit = true;
                }
            }
            "o" if !driver.user.is_empty() => {
                driver.terminal(self.seat).switch = Some(None);
                driver.terminal(self.seat).quit = true;
            }
            code => {
                if let Some(n) = code
                    .chars()
                    .next()
                    .and_then(|c| c.to_digit(10))
                    .filter(|n| *n >= 1 && *n as usize <= count)
                {
                    self.open_listed(driver, n as usize - 1);
                }
            }
        }
    }

    fn open_listed(&mut self, driver: &mut Driver, index: usize) {
        let Some(service) = self.available.get(index).cloned() else {
            return;
        };
        self.home_selected = index;
        if let Err(error) = self.open(driver, &service) {
            self.notice = format!("{service} could not be opened: {error:#}");
            self.front = None;
        }
    }

    pub fn mouse(&mut self, driver: &mut Driver, kind: &str, x: u16, y: u16) {
        if self.moved.is_some() {
            return;
        }
        // The chooser of files declares its rows as a view does.
        if let Some((_, picker)) = self.chooser.as_ref().filter(|_| {
            driver
                .question(self.seat)
                .is_some_and(|question| question.is_chooser())
        }) {
            let (vx, vy, cols, rows) = screen::view_region(self.size.0, self.size.1);
            if kind == "down" && x >= vx && y >= vy && x < vx + cols && y < vy + rows {
                if let Some(code) = picker
                    .frame(cols, rows)
                    .hit_at(x - vx, y - vy)
                    .map(str::to_string)
                {
                    self.chooser_key(
                        driver,
                        &Key {
                            code,
                            ctrl: false,
                            alt: false,
                        },
                    );
                }
            }
            return;
        }
        if driver.question(self.seat).is_some() {
            return;
        }
        // The client's bar: its own regions, which no view declares or sees.
        if y == 0 {
            if kind == "down" && self.presenting.is_none() {
                self.bar_press(driver, x);
            }
            return;
        }
        let (vx, vy, cols, rows) = screen::view_region(self.size.0, self.size.1);
        if x < vx || y < vy || x >= vx + cols || y >= vy + rows {
            return;
        }
        // The client's own Settings page is the keyboard's.
        if self.settings.is_some() {
            return;
        }
        // The client's own sign-in screen declares its rows as a view does.
        if let Some(signin) = self.signin.as_ref() {
            if kind == "down" {
                if let Some(code) = signin
                    .frame(cols, rows)
                    .hit_at(x - vx, y - vy)
                    .map(str::to_string)
                {
                    self.key(
                        driver,
                        Key {
                            code,
                            ctrl: false,
                            alt: false,
                        },
                    );
                }
            }
            return;
        }
        match self.view() {
            Some(view) => {
                // A press on a region the view declared for what it drew
                // is the key that region stands for: the same message.
                let key = match kind {
                    "down" => self
                        .front
                        .as_ref()
                        .and_then(|app| driver.term(self.seat).frames.get(app))
                        .and_then(|frame| frame.hit_at(x - vx, y - vy))
                        .map(str::to_string),
                    _ => None,
                };
                if let Some(code) = key {
                    return self.key(
                        driver,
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
                driver.tell_view(self.seat, &view, "mouse", psio::to_pssz(&(mouse,)));
                self.settle(driver);
            }
            // The home screen: a click on an app's row opens it.
            None if kind == "down" => {
                if let Some(index) = (y - vy)
                    .checked_sub(HOME_FIRST_ROW)
                    .map(usize::from)
                    .filter(|i| *i < self.available.len())
                {
                    self.open_listed(driver, index);
                }
            }
            None => {}
        }
    }

    /// A press on the bar: `clpsi` is the home key; the account opens the
    /// client's sign-in screen (another account, or signing in).
    fn bar_press(&mut self, driver: &mut Driver, x: u16) {
        let app = self.bar_name();
        let (home, _, account) = screen::bar_regions(&app, &driver.user, &self.network);
        if home.contains(&x) {
            if self.settings.take().is_some() {
                return;
            }
            if self.signin.take().is_none() && !self.direct {
                self.toggle_home(driver);
            }
        } else if account.contains(&x) && self.signin.is_none() && self.settings.is_none() {
            driver.terminal(self.seat).sign_in_request = Some(String::new());
            self.settle(driver);
        }
    }

    /// What the bar calls what is in front.
    fn bar_name(&self) -> String {
        match (&self.signin, &self.front) {
            _ if self.settings.is_some() => "settings".to_string(),
            (Some(_), _) => "sign in".to_string(),
            (None, Some(service)) => service.clone(),
            (None, None) => "home".to_string(),
        }
    }

    /// The home screen, as a frame: clpsi draws it as a view draws its own.
    fn home(&self, driver: &Driver) -> term::Frame {
        let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
        let mut runs = Vec::new();
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| {
            runs.push(term::Run {
                x: 2,
                y,
                text,
                fg,
                bg: 0,
                style,
            });
        };
        line(1, "Your apps".to_string(), 15, term::style::BOLD);
        if self.available.is_empty() {
            line(
                HOME_FIRST_ROW,
                "No app with a terminal view was found. (`clpsi apps` says what there is.)"
                    .to_string(),
                9,
                0,
            );
        }
        for (i, service) in self.available.iter().enumerate() {
            let open = self.open.iter().any(|o| o == service);
            let mark = if i == self.home_selected { "▸" } else { " " };
            // (By the name a person reads, where the app has one: the one list, psibase_client_plugin::apps.)
            let name = psibase_client_plugin::apps::name_of(service);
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
        let accounts = driver.accounts();
        let who = if driver.user.is_empty() {
            "nobody is signed in".to_string()
        } else {
            format!("signed in as {}", driver.user)
        };
        line(below, format!("Accounts: {who}"), 15, term::style::BOLD);
        let others: Vec<&String> = accounts.iter().filter(|a| **a != driver.user).collect();
        let text = match others.len() {
            0 => "No other account's key is in the vault (`clpsi key import`).".to_string(),
            _ => format!(
                "Also in the vault: {}.  u switches to the next.",
                others
                    .iter()
                    .map(|a| a.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        line(below + 1, text, 9, 0);
        term::Frame {
            cols,
            rows,
            runs,
            cursor: None,
            hits: None,
        }
    }

    pub fn grid(&self, driver: &Driver) -> Grid {
        if let Some((what, how, _)) = &self.moved {
            return screen::host_notice(
                self.size.0,
                self.size.1,
                &[
                    format!("clpsi: {what}."),
                    String::new(),
                    format!("Press Enter to continue {how}."),
                    "What was open here (a question, a half-typed command) is discarded: it was for the session that is over.".to_string(),
                ],
            );
        }
        let home;
        let chooser = self.chooser.as_ref().filter(|_| {
            driver
                .question(self.seat)
                .is_some_and(|question| question.is_chooser())
        });
        let (name, frame, hint) = match (&self.signin, &self.front) {
            // The client's chooser of files, in the view's region.
            _ if chooser.is_some() => {
                let (_, picker) = chooser.unwrap();
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = picker.frame(cols, rows);
                ("your files", Some(&home), picker.hint())
            }
            // The client's Settings page, in the view's region.
            _ if self.settings.is_some() => {
                let settings = self.settings.as_ref().unwrap();
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = settings.frame(cols, rows);
                ("settings", Some(&home), settings.hint())
            }
            (Some(signin), _) => {
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = signin.frame(cols, rows);
                ("sign in", Some(&home), signin.hint())
            }
            (None, front) => match front {
                Some(service) => (
                    service.as_str(),
                    driver.term(self.seat).frames.get(service),
                    driver
                        .term(self.seat)
                        .hints
                        .get(service)
                        .map(String::as_str)
                        .unwrap_or(""),
                ),
                None => {
                    home = self.home(driver);
                    ("home", Some(&home), "↑↓ and Enter, or a number: open an app   s settings   u switch account   o sign out   q quit")
                }
            },
        };
        // The way out is always said, and is always the client's.
        let leave = if self.presenting.is_some() {
            "F1 back, undecided".to_string()
        } else if self.settings.is_some() {
            "F1 leaves Settings  Ctrl-C leaves".to_string()
        } else if self.signin.is_some() {
            "Esc back  F2 settings  Ctrl-C leaves".to_string()
        } else if self.direct {
            "Ctrl-C leaves".to_string()
        } else if self.at_home() {
            match &self.back {
                Some(back) => format!("F1 back to {back}  Ctrl-C leaves"),
                None => "Ctrl-C leaves".to_string(),
            }
        } else {
            "Esc back  F1 or ^G home  Ctrl-C leaves".to_string()
        };
        // A second clpsi of this user: it has a broker and plugin instances
        // of its own, so what it shows is its own reading. Said where no
        // view can draw.
        let who = match driver.second_view {
            true => format!("{} (second view: separate from the first)", driver.user),
            false => driver.user.clone(),
        };
        let chrome = Chrome {
            app: name,
            user: &who,
            network: &self.network,
            connection: &driver.connection,
            block: driver.head.map(|h| h.block),
            hint,
            notice: &self.notice,
            presenting: self
                .presenting
                .as_ref()
                .map(|(p, _)| (p.asker.as_str(), p.app.as_str())),
            leave: &leave,
            question: driver.question(self.seat),
            selected: self.selected,
            typed: &self.typed,
        };
        screen::compose(self.size.0, self.size.1, &chrome, frame)
    }
}

/// The row of the home screen its first app is on.
const HOME_FIRST_ROW: u16 = 3;

/// The account after `current` among those the vault has a key for.
fn next_account(accounts: &[String], current: &str) -> Option<String> {
    let others: Vec<&String> = accounts.iter().filter(|a| a.as_str() != current).collect();
    let at = accounts.iter().position(|a| a == current);
    match at {
        Some(at) => accounts
            .iter()
            .cycle()
            .skip(at + 1)
            .take(accounts.len())
            .find(|a| a.as_str() != current)
            .cloned(),
        None => others.first().map(|a| a.to_string()),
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
        2 => C::Rgb {
            r: (color >> 16) as u8,
            g: (color >> 8) as u8,
            b: color as u8,
        },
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
    use crossterm::style::{
        Attribute, Print, SetAttribute, SetBackgroundColor, SetForegroundColor,
    };
    use crossterm::{cursor, queue};
    let same_size = previous.map_or(false, |p| p.cols == grid.cols && p.rows == grid.rows);
    for y in 0..grid.rows {
        let row = |g: &Grid| {
            g.cells[y as usize * g.cols as usize..(y as usize + 1) * g.cols as usize].to_vec()
        };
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
                queue!(
                    out,
                    SetAttribute(Attribute::Reset),
                    SetForegroundColor(colour(cell.fg)),
                    SetBackgroundColor(colour(cell.bg))
                )?;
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

/// The terminal's size, where there is a terminal.
pub fn terminal_size() -> Result<(u16, u16)> {
    let size = crossterm::terminal::size()?;
    if size.0 == 0 || size.1 == 0 {
        bail!("this is not a terminal: for scripts there are `clpsi call` and `clpsi open --headless`");
    }
    Ok(size)
}

/// clpsi, full screen, until the user leaves it (or asks to be somebody else).
pub async fn interactive(mut app: Seat) -> Result<Outcome> {
    crossterm::terminal::enable_raw_mode()?;
    let _restore = Restore;
    let mut out = std::io::stdout();
    crossterm::execute!(
        out,
        crossterm::terminal::EnterAlternateScreen,
        ct::EnableMouseCapture
    )?;

    // The terminal is read on a thread of its own: ONE for the life of the
    // program. A session ends and another begins when the user signs in or
    // out; a reader per session would leave the old one waiting in `read`,
    // where it takes the next key and drops it.
    static EVENTS: std::sync::OnceLock<
        tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<ct::Event>>,
    > = std::sync::OnceLock::new();
    let mut rx = EVENTS
        .get_or_init(|| {
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            std::thread::spawn(move || {
                while let Ok(event) = ct::read() {
                    if tx.send(event).is_err() {
                        break;
                    }
                }
            });
            tokio::sync::Mutex::new(rx)
        })
        .lock()
        .await;

    let mut shown: Option<Grid> = None;
    loop {
        if let Some(outcome) = app.over() {
            return Ok(outcome);
        }
        let grid = app.grid();
        if shown.as_ref() != Some(&grid) {
            paint(&mut out, &grid, shown.as_ref())?;
            shown = Some(grid);
        }
        // Whichever comes first: the terminal, or the network and the socket.
        tokio::select! {
            _ = app.step(Duration::from_millis(250)) => {}
            event = rx.recv() => {
                let Some(event) = event else { return Ok(app.leave()) };
                if terminal_event(&mut app, event) {
                    return Ok(app.leave());
                }
                while let Ok(event) = rx.try_recv() {
                    if terminal_event(&mut app, event) {
                        return Ok(app.leave());
                    }
                }
            }
        }
    }
}

/// One event of the terminal. `true`: the user leaves.
fn terminal_event(app: &mut Seat, event: ct::Event) -> bool {
    match event {
        ct::Event::Key(key) if key.kind != KeyEventKind::Release => {
            // clpsi's own keys: no view sees them.
            if key.modifiers.contains(KeyModifiers::CONTROL)
                && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('q'))
            {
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
async fn idle(app: &mut Seat, quiet: Duration, limit: Duration) {
    // (First whatever the last key caused, where another process acts on it.)
    app.acted().await;
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if !app.step(quiet).await {
            break;
        }
    }
}

/// The app with no terminal: `script` is keys and waits, separated by
/// spaces; the screen as text is written where a `dump` says, and at the end.
///
/// ```text
/// a  :  Enter Esc Tab Up Down Left Right Backspace Space PageDown ...   a key
/// F1                               clpsi's own: the home screen (the apps)
/// text:alice                       the characters, one key each
/// wait:500                         let 500 ms pass
/// until:105.0000                   wait until the screen shows this text (at most 30 s)
/// gone:Sending                     wait until the screen no longer shows it
/// dump                             write the screen now
/// colours                          write where clpsi's reserved colour is
/// ```
pub async fn headless(mut app: Seat, script: &str) -> Result<Outcome> {
    let mut out = std::io::stdout();
    idle(&mut app, Duration::from_millis(150), Duration::from_secs(5)).await;
    let mut ended = None;
    for token in script.split_whitespace() {
        if let Some(ms) = token.strip_prefix("wait:") {
            let end = Instant::now() + Duration::from_millis(ms.parse()?);
            while Instant::now() < end {
                app.step(end - Instant::now()).await;
            }
        } else if let Some(text) = token
            .strip_prefix("until:")
            .or_else(|| token.strip_prefix("gone:"))
        {
            let want = token.starts_with("until:");
            let text = text.replace('_', " ");
            let end = Instant::now() + Duration::from_secs(30);
            while app.grid().to_text().contains(&text) != want {
                if Instant::now() >= end || app.lost() {
                    write!(out, "{}", app.grid().to_text())?;
                    bail!(
                        "the screen never {} `{text}`",
                        if want { "showed" } else { "lost" }
                    );
                }
                app.step(Duration::from_millis(100)).await;
            }
        } else if token == "dump" {
            writeln!(out, "{}----", app.grid().to_text())?;
        } else if token == "colours" {
            writeln!(out, "{}----", app.grid().reserved_map())?;
        } else if let Some(text) = token.strip_prefix("text:") {
            for ch in text.chars() {
                let ch = if ch == '_' { ' ' } else { ch };
                app.key(Key {
                    code: ch.to_string(),
                    ctrl: false,
                    alt: false,
                });
            }
        } else if let Some(at) = token.strip_prefix("click:") {
            // A press of the pointer at a cell of the terminal: `click:x,y`.
            let (x, y) = at.split_once(',').ok_or_else(|| anyhow!("click:x,y"))?;
            app.mouse("down", x.parse()?, y.parse()?);
        } else if let Some(text) = token.strip_prefix("clickon:") {
            // A press on the first place the screen shows a text.
            let text = text.replace('_', " ");
            let screen = app.grid().to_text();
            let found = screen.lines().enumerate().find_map(|(y, line)| {
                line.find(&text)
                    .map(|at| (line[..at].chars().count() as u16, y as u16))
            });
            let (x, y) =
                found.ok_or_else(|| anyhow!("the screen does not show `{text}` to press on"))?;
            app.mouse("down", x, y);
        } else {
            let (code, ctrl) = match token {
                "Space" => (" ".to_string(), false),
                "Ctrl-G" => ("g".to_string(), true),
                other => (other.to_string(), false),
            };
            app.key(Key {
                code,
                ctrl,
                alt: false,
            });
        }
        idle(&mut app, Duration::from_millis(60), Duration::from_secs(2)).await;
        if let Some(outcome) = app.over() {
            ended = Some(outcome);
            break;
        }
    }
    write!(out, "{}", app.grid().to_text())?;
    Ok(match ended {
        Some(outcome) => outcome,
        None => app.leave(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::tests::{a_driver, answer_of, asks_host, the_view_asks};
    use crate::views::tests::Fake;
    use psibase_client_plugin::host;

    fn press(app: &mut App, driver: &mut Driver, codes: &[&str]) {
        for code in codes {
            app.key(
                driver,
                Key {
                    code: code.to_string(),
                    ctrl: false,
                    alt: false,
                },
            );
        }
    }

    /// A plugin's request for the user's files brings up clpsi's OWN
    /// chooser on the terminal whose view asked: in the view's region,
    /// under a bar in clpsi's colour that names the app; every key goes
    /// to it and none to the view; what is taken there is the answer.
    #[test]
    fn the_chooser_of_files_is_clpsis_own_screen_and_takes_every_key_until_it_is_answered() {
        let (mut driver, plugin, home) = a_driver("tui-chooser", true);
        let dir = std::fs::canonicalize(&home.0).unwrap().join("device");
        std::fs::create_dir_all(dir.join("site")).unwrap();
        std::fs::write(dir.join("a.txt"), b"abc").unwrap();
        std::fs::write(dir.join("b.txt"), b"defg").unwrap();
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        // (The directory the terminal was started in: where its chooser opens.)
        driver.terminal(1).cwd = Some(dir.clone());
        let mut app = App::new(&mut driver, 1, true, Vec::new(), "psibase.test", (100, 20));
        let view = Fake::default();
        driver.open_view(1, "shop", Box::new(view.clone()));
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        let serving = the_view_asks(&mut driver, &plugin, &view, 1);
        let options = host::PickOptions {
            title: "add to @alice".to_string(),
            multiple: true,
            files: true,
            folders: true,
        };
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            20,
            "pick_files",
            &(options.clone(),),
        );
        app.settle(&mut driver);

        let grid = app.grid(&driver);
        let text = grid.to_text();
        assert!(
            text.contains("Choose files of this computer   ·   add to @alice"),
            "{text}"
        );
        assert!(
            text.contains("[ ] site/") && text.contains("[ ] a.txt") && text.contains("3 B"),
            "{text}"
        );
        // The bar is clpsi's, in the colour no view can use, and names the app that asked.
        let last = text.lines().last().unwrap();
        assert!(
            last.contains("⚠ clpsi, for the app shop:") && last.contains("Space mark"),
            "{last}"
        );
        assert!(crate::screen::is_reserved(grid.at(3, 19).bg));
        // No box of a question is drawn over it.
        assert!(!text.contains("clpsi asks, for the app"));

        // Keys are the chooser's: the view hears none of them.
        let heard = view.got().len();
        press(&mut app, &mut driver, &["b", ".", "t"]);
        assert!(app.grid(&driver).to_text().contains("Filter  b.t"));
        assert_eq!(view.got().len(), heard);
        assert!(plugin.replies(20).is_empty());
        // Enter takes the file the arrow is on: the plugin has a handle, and the view is back.
        press(&mut app, &mut driver, &["Enter"]);
        let picked: Vec<host::Picked> = answer_of(&plugin, 20);
        assert_eq!(
            picked
                .iter()
                .map(|p| (p.path.as_str(), p.size))
                .collect::<Vec<_>>(),
            [("b.txt", 4)]
        );
        assert!(
            driver.question(1).is_none() && !app.grid(&driver).to_text().contains("Choose files")
        );

        // The next chooser opens where the last one was left; Esc there: nothing is chosen.
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            21,
            "pick_files",
            &(options,),
        );
        app.settle(&mut driver);
        press(&mut app, &mut driver, &["Down", "Right"]);
        assert!(app.grid(&driver).to_text().contains("/device/site"));
        press(&mut app, &mut driver, &["Esc"]);
        assert!(answer_of::<Vec<host::Picked>>(&plugin, 21).is_empty());
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            22,
            "save_file",
            &("report.pdf".to_string(),),
        );
        app.settle(&mut driver);
        let text = app.grid(&driver).to_text();
        assert!(
            text.contains("Keep a file on this computer")
                && text.contains("/device/site")
                && text.contains("Name  report.pdf"),
            "{text}"
        );
        press(&mut app, &mut driver, &["Enter"]);
        let kept: Option<host::Picked> = answer_of(&plugin, 22);
        assert_eq!(kept.unwrap().name, "report.pdf");
        assert!(dir.join("site/.report.pdf.part").exists());
    }

    /// A view that counts the keys it is sent.
    fn keys_heard(view: &Fake) -> usize {
        view.got().len()
    }

    // FAULT CAUGHT: THE SETTINGS PAGE NOT THE CLIENT'S OWN. A key typed on
    // it reaching the app behind it (the view then acts on "Enter" meant
    // for a row of Settings); the page opening from inside an app, where
    // `s` and F2 are the app's keys; the page with no way out, or its way
    // out leaving clpsi; and the sign-in screen swallowing F2 so that the
    // page cannot be reached from it.
    // Shown failing: with the page's keys also sent on to the view in front.
    #[test]
    fn the_settings_page_is_clpsis_own_and_opens_only_from_clpsis_own_pages() {
        let (mut driver, _plugin, _home) = a_driver("tui-settings", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = App::new(
            &mut driver,
            1,
            false,
            vec!["shop".to_string()],
            "psibase.test",
            (100, 30),
        );
        let view = Fake::default();
        driver.open_view(1, "shop", Box::new(view.clone()));
        app.settle(&mut driver);
        let shows = |app: &App, driver: &Driver| app.grid(driver).to_text();

        // In an app, `s` and F2 are the app's: no Settings page.
        app.front = Some("shop".to_string());
        let heard = keys_heard(&view);
        press(&mut app, &mut driver, &["s", "F2"]);
        assert!(app.settings.is_none());
        assert_eq!(keys_heard(&view), heard + 2);

        // From clpsi's own list: `s`. The list says so.
        app.front = None;
        assert!(
            shows(&app, &driver).contains("s settings"),
            "{}",
            shows(&app, &driver)
        );
        press(&mut app, &mut driver, &["s"]);
        let text = shows(&app, &driver);
        assert!(
            app.settings.is_some() && text.contains("Settings") && !text.contains("Your apps"),
            "{text}"
        );
        // Its keys are its own, with an app open behind it.
        app.front = Some("shop".to_string());
        let heard = keys_heard(&view);
        press(&mut app, &mut driver, &["Down", "Enter", "x", "Esc"]);
        assert_eq!(
            keys_heard(&view),
            heard,
            "a key of the Settings page reached the app behind it"
        );
        app.front = None;
        // The home key leaves it, and clpsi goes on.
        press(&mut app, &mut driver, &["s", "F1"]);
        assert!(app.settings.is_none() && !driver.term(1).quit);
        // Esc, from its list of sections, too.
        press(&mut app, &mut driver, &["s", "Esc"]);
        assert!(app.settings.is_none() && shows(&app, &driver).contains("Your apps"));

        // From the sign-in screen: F2; and leaving it is back at the sign-in screen.
        app.show_sign_in(&driver);
        assert!(
            shows(&app, &driver).contains("F2 settings"),
            "{}",
            shows(&app, &driver)
        );
        press(&mut app, &mut driver, &["F2"]);
        assert!(app.settings.is_some() && app.signin.is_some());
        press(&mut app, &mut driver, &["Esc"]);
        assert!(app.settings.is_none() && app.signin.is_some());
    }
}
