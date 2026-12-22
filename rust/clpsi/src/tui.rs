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
            Seat::Local(app, driver) => {
                // (Nobody tells this process that the home's session was
                // written: it looks now, before the key goes anywhere.)
                app.looks_at_the_session(driver);
                app.key(driver, key)
            }
            Seat::Remote(remote) => remote.key(key),
        }
    }

    fn mouse(&mut self, kind: &str, x: u16, y: u16) {
        match self {
            Seat::Local(app, driver) => {
                app.looks_at_the_session(driver);
                app.mouse(driver, kind, x, y)
            }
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

    /// THE USER LEAVES CLPSI (Ctrl-C): how that ends the session, now.
    /// None: a choice of the settings is on its way, and the session ends
    /// when that is at its end ([`Seat::over`]; the whole screen says so
    /// meanwhile: [`App::leaves`]). Said again, it ends now.
    fn leaving(&mut self) -> Option<Outcome> {
        match self {
            Seat::Local(app, driver) => app.leaves(driver, true).then(|| app.outcome(driver)),
            Seat::Remote(remote) => remote.leaving(),
        }
    }

    /// The terminal is gone, or a script is at its end: nobody is there to
    /// press anything any more. A choice of the settings that is on its
    /// way is carried to its end first (a wait that has an end:
    /// [`App::leaves`]); then how the session ended.
    async fn gone(&mut self) -> Outcome {
        match self {
            Seat::Local(app, driver) => {
                app.leaves(driver, false);
                while !app.over(driver) {
                    app.step(driver, crate::driver::NO_LIMIT).await;
                }
                app.outcome(driver)
            }
            Seat::Remote(remote) => {
                let mut ended = remote.leaving();
                loop {
                    if let Some(outcome) = ended {
                        break outcome;
                    }
                    remote.step(crate::driver::NO_LIMIT).await;
                    ended = remote.outcome();
                }
            }
        }
    }

    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving: once ([`App::last_words`]).
    fn last_words(&mut self) -> Option<String> {
        match self {
            Seat::Local(app, _) => app.last_words(),
            Seat::Remote(remote) => remote.last_words(),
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
    /// The home screen's list: the digits of a number typed so far while
    /// a longer one is possible, until when that waits, and the first row
    /// shown (the rule of `term::numbered`, as the landing page's view).
    home_typed: String,
    home_due: Option<Instant>,
    home_offset: usize,
    /// What an app in the background said last, and which app.
    notice: String,
    /// WHAT CLPSI TELLS THE PERSON OF TRANSACTIONS APPS SENT IN THE
    /// BACKGROUND ([`crate::background::Told`]), the oldest first. The
    /// oldest is on the bars, in clpsi's own colour, UNTIL THE PERSON LETS
    /// IT GO with the client's own key (F1 or Ctrl-G) or a press on the
    /// title bar; then the next is. Nothing else lets one go: not an app
    /// that comes to the front, not a view a plugin has presented, not an
    /// app's `notice`.
    told: std::collections::VecDeque<crate::background::Told>,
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
    /// The client's own settings at this terminal
    /// ([`crate::settings_screen`]): their screen while it is shown, and A
    /// CHOICE ON ITS WAY INTO THE FILE, which this loop carries to its end
    /// whether or not the screen is shown ([`App::settle`]). Until it is
    /// at its end the session is not over ([`App::over`]).
    settings: crate::settings_screen::Settings,
    /// What the bar was made to say of a choice that was not written with
    /// its screen gone (the frame's notice as it was set then; empty:
    /// nothing): a choice made after it takes that line off.
    settings_said: String,
    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving: for the plain terminal, after
    /// the screen is put back ([`App::last_words`]).
    last_words: Option<String>,
    /// The view the person's LAST key went to (a press on a region a view
    /// declared is that key): what lets that view, and no other, bring the
    /// client's settings screen up. It is over with any other act of
    /// theirs (a key that went elsewhere, a press of the pointer) and when
    /// that screen is left: what a view asks of itself, on a clock or in a
    /// loop, brings nothing up, so no view can keep the screen coming back
    /// or stand in the way home.
    keyed: Option<String>,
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
        // (In the one order apps are numbered in, whatever order they were found in.)
        let available = psibase_client_plugin::apps::in_order(available, |app| app.as_str());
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
            home_typed: String::new(),
            home_due: None,
            home_offset: 0,
            notice: String::new(),
            told: std::collections::VecDeque::new(),
            presenting: None,
            left: std::collections::HashSet::new(),
            network: network.to_string(),
            size,
            selected: 0,
            typed: String::new(),
            home,
            signin: None,
            settings: crate::settings_screen::Settings::of(seat),
            settings_said: String::new(),
            last_words: None,
            keyed: None,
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
    pub fn wants_key(&mut self, driver: &mut Driver) -> Option<String> {
        let wanted = self.signin.as_mut().and_then(|signin| signin.wanted());
        // (The wait for the terminal's answer began: the screen's wake is for its end.)
        self.signin_wake(driver);
        wanted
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

    /// Whether this terminal's session is over (see [`App::outcome`]). NOT
    /// WHILE A CHOICE OF THE SETTINGS IS ON ITS WAY: a person who chose
    /// with Enter and then left clpsi has chosen, and the choice is
    /// carried to its end first ([`App::settle`]; that the wait has an
    /// end: [`App::leaves`]).
    pub fn over(&self, driver: &Driver) -> bool {
        driver.term(self.seat).quit && self.settings.changing_to().is_none()
    }

    /// THE PERSON AT THIS TERMINAL LEAVES CLPSI (`said`: by their own
    /// word, Ctrl-C; else their terminal is gone, and nobody is there to
    /// say anything). `true`: the session is over now. `false`: A CHOICE
    /// OF THE SETTINGS IS ON ITS WAY, and the session is over when that is
    /// at its end ([`App::over`]). Until then the whole screen says what
    /// is waited for ([`App::grid`]), and nothing typed goes anywhere. SAID
    /// AGAIN, it is over now: nobody is kept who will not wait.
    ///
    /// THE WAIT HAS AN END. A choice asks Home's plugin at most
    /// [`crate::settings::TRIES`] times to write and, between two of
    /// those, once for the file. Each of these has the broker's time for a
    /// module's answer
    /// ([`psibase_broker::broker::REQUEST_TIMEOUT_MS`]) and ends badly when
    /// that is over. That time stands still only while a person sits at a
    /// question; from now on a question at THIS terminal is answered as a
    /// terminal that has gone answers it, and a view that is to be
    /// presented here is not ([`App::settle`]).
    pub fn leaves(&mut self, driver: &mut Driver, said: bool) -> bool {
        let terminal = driver.terminal(self.seat);
        let again = std::mem::replace(&mut terminal.quit, true);
        self.settings.changing_to().is_none() || (said && again)
    }

    /// Why a choice of the settings was not written, where it came to its
    /// end while this terminal was leaving: once. It is said on the plain
    /// terminal, after the screen is put back.
    pub fn last_words(&mut self) -> Option<String> {
        self.last_words.take()
    }

    /// The terminal has gone and the driver goes on without it (a broker
    /// process): a presentation it was shown is over, undecided, and what
    /// was the terminal's in the driver is dropped.
    pub fn leave(mut self, driver: &mut Driver) {
        self.leave_presentation(driver);
        // (Its sign-in screen goes with it, and that screen's wake.)
        self.signin = None;
        self.signin_wake(driver);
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
            .delivering(driver.hand_over(self.seat))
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
        self.home_waited(driver);
        self.sync_chooser(driver);
        // An app sent a transaction in the background: what clpsi tells the
        // person of each, kept for the bars.
        self.told.extend(driver.terminal(self.seat).acted.drain(..));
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
        // A view asked for the client's own settings screen
        // (`term::screen::Api::settings`). ONLY THE VIEW THE PERSON IS IN IS
        // HEARD, AND ONLY AFTER A KEY THEY GAVE IT: the one in front, their
        // last key its own, with no sign-in screen over it, and not a view
        // brought up for another app's decision. What any other view asked,
        // and what a view asks of itself, is dropped here, and nothing is
        // kept for later: asked for over and over, it is the one screen,
        // and once that is left only a key of the person's brings another.
        let asked = std::mem::take(&mut driver.terminal(self.seat).settings_asked);
        let heard = self
            .front
            .as_ref()
            .is_some_and(|front| asked.contains(front) && self.keyed.as_ref() == Some(front));
        if heard && self.signin.is_none() && self.presenting.is_none() {
            self.settings_shown(driver);
        }
        // THIS TERMINAL IS LEAVING and waits only for a choice of the settings that is on its
        // way ([`App::leaves`]): nobody is at it any more. Its settings screen is over, and a
        // question that is open here, or comes up, is answered as a terminal that has gone
        // answers it: the wait for the choice's end is never a wait for a person.
        let leaving = driver.term(self.seat).quit;
        if leaving && self.settings.changing_to().is_some() {
            self.settings_left(driver);
            while driver.question(self.seat).is_some() {
                driver.answer(self.seat, Answer::Gone);
            }
        }
        // The client's own settings: what their screen asked for has come, or not yet; and A
        // CHOICE ON ITS WAY is carried on, with the screen shown or not. Where it ends badly
        // with no screen to say so, the sentence the screen would have shown is said on the
        // frame, where the client's own sentences are said; or, where this terminal is
        // leaving, kept for its plain screen (there is no frame after it).
        if let Some(why) = self.settings.settle(driver) {
            match leaving {
                true => self.last_words = Some(why),
                false => {
                    self.notice = format!("settings: {why}");
                    self.settings_said = self.notice.clone();
                }
            }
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
            if driver.term(self.seat).quit
                || self
                    .left
                    .contains(&(presentation.app.clone(), presentation.request.clone()))
            {
                // The user walked away from this one, or is leaving clpsi: it waits in its app.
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
                    // (The person is taken to that view: the client's settings screen is over.)
                    self.settings_left(driver);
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

    /// THE PERSON AT A TERMINAL WHOSE SESSION RUNS IN ITS OWN PROCESS DID
    /// SOMETHING (a key, a press of the pointer): the home's session file
    /// is read now, before what they did goes anywhere. Such a process has
    /// no socket on which a writer of the file could tell it (a broker
    /// process has, and is told: `brokerd::kind::SESSION`), and it reads
    /// the file on no clock: here, and where a transaction reaches the
    /// key ([`Driver::look_at_session`]). Where another process changed
    /// the session, this terminal says so on its whole screen, and what
    /// was typed goes nowhere ([`App::key`]).
    pub fn looks_at_the_session(&mut self, driver: &mut Driver) {
        driver.look_at_session();
        self.session_notice(driver);
    }

    /// What the driver found of the home's session, on this terminal:
    /// another terminal signed out, or in as somebody. Said on the whole
    /// screen, in clpsi's own colour; the user says when to go on.
    /// (Nothing is read here.) `true`: the screen changed.
    fn session_notice(&mut self, driver: &mut Driver) -> bool {
        if self.moved.is_none() && !self.over(driver) {
            if let Some((what, how)) = driver.session_moved() {
                self.moved(what, how);
                return true;
            }
        }
        false
    }

    /// One step of a session that has the driver to itself.
    pub async fn step(&mut self, driver: &mut Driver, limit: Duration) -> bool {
        // (What a transaction found when it reached the key, in the step
        // before this one.)
        if self.session_notice(driver) {
            return true;
        }
        // (As long as the caller says: the driver's step ends by itself
        // when a time somebody set is reached, with a question open too.)
        let handled = driver.step(limit).await;
        self.after(driver).await || handled
    }

    /// What this terminal does after the driver stepped (a broker process
    /// steps its one driver once and then lets each terminal act): it
    /// acts on what came up for it, and its sign-in screen goes on.
    pub async fn after(&mut self, driver: &mut Driver) -> bool {
        self.settle(driver);
        // What the browser brought for this terminal's sign-in screen: it
        // came on the driver's channel, which the loop waited on. (With no
        // screen that waits for it, it is dropped.) And what time did to
        // that screen.
        let handed = driver.handed_over(self.seat);
        let mut handled = false;
        if let Some(signin) = self.signin.as_mut() {
            for (handoff, delivery) in handed {
                handled |= signin.delivered(handoff, delivery, driver.vault());
            }
            handled |= signin.time_passed();
        }
        self.signin_wake(driver);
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
            self.signin_wake(driver);
            return true;
        }
        handled
    }

    /// THE SIGN-IN SCREEN'S OWN WAKE. While it shows what changes with
    /// time alone (the countdown of the wait for the browser; the wait
    /// for this terminal's answer about a kept passphrase) it has ONE
    /// wake pending, for the moment that next changes, as a view has
    /// ([`Driver::wake`]): the loop turns then, and the screen is looked
    /// at. A wake that is pending is left as it is: asked for again at
    /// every turn of the loop, it would never come. When the screen
    /// shows nothing of the kind, or is gone, its wake is taken back, and
    /// nothing wakes the terminal for it.
    fn signin_wake(&mut self, driver: &mut Driver) {
        use crate::driver::SIGN_IN_WAKE;
        let wanted = self.signin.as_ref().and_then(|signin| signin.wake_ms());
        match (wanted, driver.wake_pending(self.seat, SIGN_IN_WAKE)) {
            (Some(ms), None) => driver.wake(self.seat, SIGN_IN_WAKE, ms),
            (None, Some(_)) => driver.wake(self.seat, SIGN_IN_WAKE, 0),
            _ => {}
        }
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
        // (Until this key is handed to a view, the person's last key went to none.)
        self.keyed = None;
        // (This terminal is leaving: nothing typed here goes anywhere any more.)
        if driver.term(self.seat).quit {
            return;
        }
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
            // The client's own sign-in screen takes every key while shown.
            if let Some(signin) = self.signin.as_mut() {
                if let crate::signin::Step::Leave = signin.key(&key, driver.vault()) {
                    self.signin = None;
                }
                // (A key may have begun the wait for the browser, or ended it.)
                self.signin_wake(driver);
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
            // What clpsi tells of a transaction sent in the background is
            // on the bars: the key lets that one go, and does nothing else.
            if home_key && self.told_shown().is_some() {
                self.told.pop_front();
                return;
            }
            // The client's own settings screen takes every key while shown:
            // no view is sent one. The home key and Esc lead back to where
            // the person was.
            if self.settings.shown() {
                let step = self.settings.key(driver, &key);
                if home_key || step == crate::settings_screen::Step::Leave {
                    self.settings_left(driver);
                }
                // (A choice is on its way: what the bar says of an earlier one that was not
                // written is over.)
                if self.settings.changing_to().is_some() {
                    let said = std::mem::take(&mut self.settings_said);
                    if self.notice == said {
                        self.notice.clear();
                    }
                }
                // (What the key asked for is carried, and what came is looked at.)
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
                    self.keyed = Some(app.clone());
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

    /// The client's own settings screen comes up, over whatever is in
    /// front (which stays as it is behind it). One at a time: asked for
    /// while it is shown, it is the one that is shown.
    fn settings_shown(&mut self, driver: &mut Driver) {
        if !self.settings.shown() {
            self.settings.show(driver);
            // (What it asked for is carried, and what came is looked at.)
            self.settle(driver);
        }
    }

    /// The settings screen is left: what was in front is in front again.
    /// (A choice on its way stays this terminal's: [`App::settle`].)
    fn settings_left(&mut self, driver: &mut Driver) {
        if self.settings.leave(driver) {
            // (The key that brought it up has had its screen.)
            self.keyed = None;
        }
    }

    /// The home screen's keys: an app by its row or its number; `u`: the
    /// next account of the vault; `t`: the settings; `o`: sign out; `q`:
    /// leave.
    fn home_key(&mut self, driver: &mut Driver, key: &Key) {
        use term::numbered::{self, Meant};
        let count = self.available.len();
        // (A number that waited is over with any key; a digit may start the wait again.)
        let waited = self.home_due.take().is_some();
        if waited {
            self.notice.clear();
        }
        match (
            key.code.as_str(),
            numbered::meant(&mut self.home_typed, &key.code, count),
        ) {
            (_, Meant::Open(index)) => self.open_listed(driver, index),
            (_, Meant::Wait(index)) => {
                self.home_selected = index;
                let name = psibase_client_plugin::apps::name_of(&self.available[index]);
                self.notice = numbered::waiting(&self.home_typed, name, count);
                self.home_due =
                    Some(Instant::now() + Duration::from_millis(numbered::WAIT_MS as u64));
                // (The driver's step ends then, and `settle` looks at the clock.)
                driver.wake(self.seat, "", numbered::WAIT_MS);
            }
            ("q", _) => driver.terminal(self.seat).quit = true,
            ("Up" | "k", _) => self.home_selected = self.home_selected.saturating_sub(1),
            ("Down" | "j", _) => {
                self.home_selected = (self.home_selected + 1).min(count.saturating_sub(1))
            }
            ("Enter", _) => self.open_listed(driver, self.home_selected),
            ("u", _) => {
                let accounts = driver.accounts();
                if let Some(next) = next_account(&accounts, &driver.user) {
                    driver.terminal(self.seat).switch = Some(Some(next));
                    driver.terminal(self.seat).quit = true;
                }
            }
            ("t", _) => self.settings_shown(driver),
            ("o", _) if !driver.user.is_empty() => {
                driver.terminal(self.seat).switch = Some(None);
                driver.terminal(self.seat).quit = true;
            }
            _ => {}
        }
        self.home_offset = self.home_window().0;
    }

    /// The home screen's list in its room: the first row shown and how
    /// many rows there is room for (what the heading, and the accounts
    /// under the list, leave of the view's region).
    fn home_window(&self) -> (usize, usize) {
        let (_, _, _, rows) = screen::view_region(self.size.0, self.size.1);
        let height = (rows.saturating_sub(HOME_FIRST_ROW + HOME_BELOW) as usize).max(1);
        let offset = term::numbered::scrolled(
            self.home_offset,
            self.home_selected,
            1,
            self.available.len(),
            height,
        );
        (offset, height)
    }

    /// The number that waited for its next digit is taken as it is.
    fn home_waited(&mut self, driver: &mut Driver) {
        if self.home_due.is_some_and(|due| Instant::now() >= due) {
            self.home_due = None;
            self.notice.clear();
            let typed = std::mem::take(&mut self.home_typed);
            if let (true, Some(index)) = (self.front.is_none(), typed.parse::<usize>().ok()) {
                self.open_listed(driver, index.saturating_sub(1));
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
        // (The home's session changed elsewhere, or this terminal is leaving: a press goes nowhere.)
        if self.moved.is_some() || driver.term(self.seat).quit {
            return;
        }
        // (A press is the person's act as a key is: their last key is the last no more. A press
        // on a region a view declared is handed on as that key, below.)
        if kind == "down" {
            self.keyed = None;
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
        // The client's own settings screen is the keys': a press in it does
        // nothing, and reaches no view behind it.
        if self.settings.shown() {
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
                let (offset, height) = self.home_window();
                if let Some(index) = (y - vy)
                    .checked_sub(HOME_FIRST_ROW)
                    .map(usize::from)
                    .filter(|row| *row < height)
                    .map(|row| row + offset)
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
        // The bar says what an app sent in the background: the press lets
        // that one go, and does nothing else.
        if self.told_shown().is_some() {
            self.told.pop_front();
            return;
        }
        let app = self.bar_name();
        let (home, _, account) = screen::bar_regions(&app, &driver.user, &self.network);
        if home.contains(&x) {
            if self.signin.take().is_none() {
                if self.settings.shown() {
                    self.settings_left(driver);
                } else if !self.direct {
                    self.toggle_home(driver);
                }
            }
            self.signin_wake(driver);
        } else if account.contains(&x) && self.signin.is_none() {
            driver.terminal(self.seat).sign_in_request = Some(String::new());
            self.settle(driver);
        }
    }

    /// What clpsi tells of a transaction sent in the background that IS ON
    /// THE BARS NOW: the oldest there is, unless the sign-in screen is up.
    /// It waits behind that: the key that would let it go is that screen's,
    /// and a press on the bar means that screen.
    /// (It waits behind a question and behind a view presented for another
    /// app's request too: the screen gives those the bars
    /// (`screen::told_on_bars`), the keys are theirs before they are the
    /// client's, and a press on the bar does nothing while they are up.)
    fn told_shown(&self) -> Option<&crate::background::Told> {
        self.told.front().filter(|_| self.signin.is_none())
    }

    /// What the bar calls what is in front.
    fn bar_name(&self) -> String {
        match (&self.signin, &self.front) {
            (Some(_), _) => "sign in".to_string(),
            _ if self.settings.shown() => "settings".to_string(),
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
        // The list scrolls with the selection; what is under it stays.
        let count = self.available.len();
        let (offset, height) = self.home_window();
        let last = (offset + height).min(count);
        let heading = match count > height {
            true => format!(
                "Your apps   {}",
                term::numbered::shown(offset, last - 1, count, offset > 0, last < count)
            ),
            false => "Your apps".to_string(),
        };
        line(1, heading, 15, term::style::BOLD);
        let digits = count.to_string().len();
        if self.available.is_empty() {
            line(
                HOME_FIRST_ROW,
                "No app with a terminal view was found. (`clpsi apps` says what there is.)"
                    .to_string(),
                9,
                0,
            );
        }
        for (i, service) in self.available.iter().enumerate().skip(offset).take(height) {
            let open = self.open.iter().any(|o| o == service);
            let mark = if i == self.home_selected { "▸" } else { " " };
            // (By the name a person reads, where the app has one: the one list, psibase_client_plugin::apps.)
            let name = psibase_client_plugin::apps::name_of(service);
            let text = format!(
                "{mark} {:>digits$}  {name:<14}{}",
                i + 1,
                if open {
                    "open, live in the background"
                } else {
                    ""
                }
            );
            line(
                HOME_FIRST_ROW + (i - offset) as u16,
                text,
                0,
                if i == self.home_selected {
                    term::style::BOLD
                } else {
                    0
                },
            );
        }
        let below = HOME_FIRST_ROW + (last - offset).max(1) as u16 + 1;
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
        // THIS TERMINAL IS LEAVING, and a choice of the settings is on its way: the whole
        // screen says what clpsi waits for, and how to leave without waiting.
        if let (true, Some(to)) = (driver.term(self.seat).quit, self.settings.changing_to()) {
            let lines = crate::settings_screen::leaving(to);
            return screen::host_notice(self.size.0, self.size.1, &lines);
        }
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
        // The client's own settings screen, for the view's region, while it is shown.
        let (_, _, view_cols, view_rows) = screen::view_region(self.size.0, self.size.1);
        let settings = self.settings.frame(view_cols, view_rows);
        let (name, frame, hint) = match (&self.signin, &self.front) {
            // The client's chooser of files, in the view's region.
            _ if chooser.is_some() => {
                let (_, picker) = chooser.unwrap();
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = picker.frame(cols, rows);
                ("your files", Some(&home), picker.hint())
            }
            (Some(signin), _) => {
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = signin.frame(cols, rows);
                ("sign in", Some(&home), signin.hint())
            }
            // The client's own settings screen, in the view's region.
            _ if settings.is_some() => ("settings", settings.as_ref(), self.settings.hint()),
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
                    ("home", Some(&home), "↑↓ and Enter, or a number: open an app   u switch account   t settings   o sign out   q quit")
                }
            },
        };
        // The way out is always said, and is always the client's.
        let leave = if self.presenting.is_some() {
            "F1 back, undecided".to_string()
        } else if self.signin.is_some() || self.settings.shown() {
            "Esc back  Ctrl-C leaves".to_string()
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
            told: self.told_shown().map(|told| (told, self.told.len() - 1)),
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
/// The lines the home screen keeps under its list: an empty one and the two of the accounts.
const HOME_BELOW: u16 = 3;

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
    let outcome = full_screen(&mut app).await;
    // (The screen is put back: what is said now stays on the plain terminal.)
    said_at_the_end(&mut app, &mut std::io::stderr());
    outcome
}

/// WHAT IS SAID ON THE PLAIN TERMINAL WHEN A SESSION HAS ENDED: why a
/// choice of the settings was not written, where it came to its end while
/// the terminal was leaving (in the sentence the settings screen would
/// have shown). A choice that was written says nothing.
pub(crate) fn said_at_the_end(app: &mut Seat, plain: &mut impl Write) {
    if let Some(why) = app.last_words() {
        let _ = writeln!(plain, "clpsi: settings: {why}");
    }
}

/// The session on the terminal's whole screen, which is put back however
/// this ends.
async fn full_screen(app: &mut Seat) -> Result<Outcome> {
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

    attended(app, &mut rx, &mut out).await
}

/// THE LOOP OF AN ATTENDED TERMINAL. The screen is painted where it
/// changed, and then the loop WAITS FOR WHAT CAN COME: an event of the
/// terminal (`events`), or the end of the session's step, which ends when
/// the network, the socket or the broker process brought something, or
/// at a time somebody set (a deadline, a wake a view or a screen asked
/// for). It has NO CLOCK OF ITS OWN: while nothing happens it does not
/// turn.
pub(crate) async fn attended(
    app: &mut Seat,
    events: &mut tokio::sync::mpsc::UnboundedReceiver<ct::Event>,
    out: &mut impl Write,
) -> Result<Outcome> {
    let mut shown: Option<Grid> = None;
    loop {
        if let Some(outcome) = app.over() {
            return Ok(outcome);
        }
        let grid = app.grid();
        if shown.as_ref() != Some(&grid) {
            paint(&mut *out, &grid, shown.as_ref())?;
            shown = Some(grid);
        }
        // Whichever comes first: the terminal, or the network and the socket.
        tokio::select! {
            _ = app.step(crate::driver::NO_LIMIT) => {}
            event = events.recv() => {
                // (The terminal itself is gone: nobody presses anything any more.)
                let Some(event) = event else { return Ok(app.gone().await) };
                // THE KEY THAT LEAVES ends the session now; or, where a choice of the
                // settings is on its way, when that is at its end (the loop goes on until
                // then, and the key pressed again ends it now).
                let mut ended = match terminal_event(app, event) {
                    true => app.leaving(),
                    false => None,
                };
                while let (None, Ok(event)) = (&ended, events.try_recv()) {
                    if terminal_event(app, event) {
                        ended = app.leaving();
                    }
                }
                if let Some(outcome) = ended {
                    return Ok(outcome);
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
        } else if let Some(text) = token.strip_prefix("exact:") {
            // As `text:`, each character as it is written (a `_` is a `_`): for a text that has them, as a sealed response does.
            for ch in text.chars() {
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
    let outcome = match ended {
        Some(outcome) => outcome,
        // (The script is at its end: a choice of the settings that is on its way is carried
        // to its end before the session is.)
        None => app.gone().await,
    };
    said_at_the_end(&mut app, &mut std::io::stderr());
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::tests::{
        a_driver, another_process_writes_the_session, answer_of, asks_host, the_view_asks,
    };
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

    /// What clpsi tells of a transaction an app sent in the background is
    /// on this terminal's bars, the oldest first, until THE PERSON lets it
    /// go with the client's own key or a press on the title bar. Nothing an
    /// app does lets it go.
    #[test]
    fn what_an_app_sent_in_the_background_stays_on_the_bars_until_the_person_lets_it_go() {
        use crate::background::{Acted, Told};
        let (mut driver, _plugin, _home) = a_driver("tui-told", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        // (Not opened for one app by name: the home key leads home here.)
        let mut app = App::new(&mut driver, 1, false, Vec::new(), "psibase.test", (100, 20));
        let view = Fake::default();
        driver.open_view(1, "shop", Box::new(view.clone()));
        app.open.push("shop".to_string());
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        let bars = |app: &App, driver: &Driver| {
            let grid = app.grid(driver);
            let text = grid.to_text();
            let reserved = crate::screen::is_reserved(grid.at(50, 0).bg)
                && crate::screen::is_reserved(grid.at(50, 19).bg);
            let first = text.lines().next().unwrap().to_string();
            (first, text.lines().last().unwrap().to_string(), reserved)
        };
        let (title, status, reserved) = bars(&app, &driver);
        assert!(title.contains("shop") && status.contains("Ctrl-C leaves") && !reserved);

        // The driver has three for this terminal (`Driver::acted`): the screen takes them, once.
        for (order, outcome) in [
            (7, Acted::Applied),
            (8, Acted::NotApplied),
            (9, Acted::NoAnswer),
        ] {
            let words = format!("cancel order {order} at its time");
            driver
                .terminal(1)
                .acted
                .push_back(Told::of("exchange1", outcome, &words));
        }
        app.settle(&mut driver);
        assert!(driver.term(1).acted.is_empty());
        let first = |app: &App, driver: &Driver| {
            let (title, status, reserved) = bars(app, driver);
            assert!(
                title.starts_with(
                    " clpsi  ⚠ exchange1 sent a background transaction. It was applied."
                ) && title.ends_with(" F1: seen (2 more)"),
                "{title}"
            );
            assert_eq!(status, " ⚠ exchange1 says: cancel order 7 at its time");
            assert!(reserved, "both bars are in clpsi's colour");
        };
        first(&app, &driver);

        // NOTHING AN APP DOES LETS IT GO: not a key that is a view's, not an app's notice, not an app that
        // comes to the front (as when a plugin has its view presented).
        let heard = view.got().len();
        press(&mut app, &mut driver, &["x", "Enter", "Esc"]);
        assert_eq!(view.got().len(), heard + 3, "the view has its keys");
        app.notice = "exchange1: nothing was sent".to_string();
        app.open(&mut driver, "shop").unwrap();
        first(&app, &driver);
        assert!(!app.grid(&driver).to_text().contains("nothing was sent"));

        // THE CLIENT'S OWN KEY lets the one that is shown go, and does nothing else: the next is shown, and
        // shop is still in front.
        press(&mut app, &mut driver, &["F1"]);
        let (title, status, reserved) = bars(&app, &driver);
        assert!(
            title.starts_with(
                " clpsi  ⚠ exchange1 sent a background transaction. It was not applied."
            ) && title.ends_with(" F1: seen (1 more)"),
            "{title}"
        );
        assert_eq!(status, " ⚠ exchange1 says: cancel order 8 at its time");
        assert!(reserved);
        assert_eq!(app.front.as_deref(), Some("shop"));
        // A press on the title bar does the same (on its `clpsi` too, which is the way home otherwise).
        app.mouse(&mut driver, "down", 2, 0);
        let (title, status, reserved) = bars(&app, &driver);
        assert!(
            title.starts_with(
                " clpsi  ⚠ exchange1 sent a background transaction. No answer: it may still be applied."
            ) && title.ends_with(" F1: seen"),
            "{title}"
        );
        assert_eq!(status, " ⚠ exchange1 says: cancel order 9 at its time");
        assert!(reserved);
        assert_eq!(app.front.as_deref(), Some("shop"));
        // The last is let go: the bars are the client's as ever...
        press(&mut app, &mut driver, &["F1"]);
        let (title, status, reserved) = bars(&app, &driver);
        assert!(
            title.contains("shop")
                && !title.contains("background transaction")
                && status.contains("Ctrl-C leaves")
                && !reserved,
            "{title}\n{status}"
        );
        assert_eq!(app.front.as_deref(), Some("shop"));
        // ...and the key is the way home again.
        press(&mut app, &mut driver, &["F1"]);
        assert_eq!(app.front, None);
    }

    /// While a question is asked the bars are the question's: what is told
    /// waits behind it, and the key that would let it go is the question's.
    #[test]
    fn what_is_told_waits_behind_a_question_and_is_not_let_go_unseen() {
        use crate::background::{Acted, Told};
        let (mut driver, plugin, _home) = a_driver("tui-told-question", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = App::new(&mut driver, 1, false, Vec::new(), "psibase.test", (100, 20));
        let view = Fake::default();
        driver.open_view(1, "shop", Box::new(view.clone()));
        app.open.push("shop".to_string());
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        let serving = the_view_asks(&mut driver, &plugin, &view, 1);
        let question = host::Question {
            title: "Really?".to_string(),
            text: "buy it".to_string(),
            choices: vec!["Yes".to_string(), "No".to_string()],
        };
        asks_host(
            &mut driver,
            &plugin,
            "shop",
            Some(serving),
            20,
            "ask",
            &(question,),
        );
        driver.terminal(1).acted.push_back(Told::of(
            "exchange1",
            Acted::Applied,
            "cancel order 7 at its time",
        ));
        app.settle(&mut driver);
        assert!(driver.question(1).is_some());
        let text = app.grid(&driver).to_text();
        assert!(
            text.contains("Really?") && !text.contains("background transaction"),
            "{text}"
        );
        // The home key and a press on the bar are not what lets it go now: it was not shown.
        press(&mut app, &mut driver, &["F1"]);
        app.mouse(&mut driver, "down", 40, 0);
        // The question is answered, and the client's sign-in screen is up: likewise.
        press(&mut app, &mut driver, &["Esc"]);
        assert!(driver.question(1).is_none());
        app.signin = Some(crate::signin::SignIn::new("alice", Vec::new(), ""));
        let text = app.grid(&driver).to_text();
        assert!(!text.contains("background transaction"), "{text}");
        app.mouse(&mut driver, "down", 40, 0);
        // That screen is left: there it is.
        app.signin = None;
        let text = app.grid(&driver).to_text();
        assert!(
            text.contains("exchange1 sent a background transaction. It was applied.")
                && text.contains("exchange1 says: cancel order 7 at its time"),
            "{text}"
        );
    }

    /// THE SIGN-IN SCREEN LOOKS FOR NOTHING ON A CLOCK. What the browser
    /// delivered comes to it from the loop, which waited for it on the
    /// driver's channel. While it shows a countdown it has one wake
    /// pending, its own; when it shows none, or is gone, it has none.
    /// (The listener is one that listens nowhere: no port is opened.)
    ///
    /// FAULTS CAUGHT: a delivery the driver drops; one the terminal does
    /// not give to its screen; a countdown with no wake; a wake asked for
    /// again at every turn of the loop; a wake that stays when the
    /// countdown is gone, at a turn and at a key.
    #[tokio::test]
    async fn the_sign_in_screen_gets_the_browsers_delivery_from_the_loop_and_is_woken_for_its_countdown_only(
    ) {
        use crate::driver::SIGN_IN_WAKE;
        use crate::handoff::Delivery;
        use crate::signin::SignIn;
        let (mut driver, _plugin, _home) = a_driver("tui-signin-loop", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = App::new(&mut driver, 1, false, Vec::new(), "psibase.test", (100, 30));
        let pending = |driver: &Driver| driver.wake_pending(1, SIGN_IN_WAKE);
        let limit = Duration::from_secs(10);
        let far = || Instant::now() + Duration::from_secs(300);
        // (No record sealed to this terminal: the screen that takes it says so, to the tab too.)
        let delivery = || {
            let (delivery, answer, _said) = Delivery::of_a_test("bm90IGEgcmVjb3Jk");
            (delivery, answer)
        };

        // The screen's list: nothing on it changes with time, and nothing is to wake the terminal.
        app.show_sign_in(&driver);
        app.after(&mut driver).await;
        assert_eq!(pending(&driver), None);

        // IT WAITS FOR THE BROWSER, with a countdown: one wake is pending, and it stays THAT one while
        // the loop turns for other things.
        let (screen, handoff) = SignIn::waiting_for_a_test(far());
        app.signin = Some(screen);
        app.after(&mut driver).await;
        let first = pending(&driver).expect("a countdown is shown and no wake is pending");
        app.after(&mut driver).await;
        assert_eq!(
            pending(&driver),
            Some(first),
            "the wake was asked for again"
        );
        // THE WAKE COMES (within the second): a step of the driver ends for it, and at the terminal's
        // turn the next one is asked for.
        let came = tokio::time::timeout(limit, async {
            while pending(&driver) == Some(first) {
                driver.step(Duration::from_secs(5)).await;
            }
        });
        assert!(came.await.is_ok(), "the screen's wake did not come");
        assert_eq!(pending(&driver), None);
        app.after(&mut driver).await;
        assert!(pending(&driver).is_some_and(|next| next != first));
        assert!(app.waits_for_the_browser());

        // THE BROWSER DELIVERS. The listener's thread hands it into the driver's channel; the next step
        // of the driver takes it from there, and at the terminal's turn the screen has it.
        let hand = driver.hand_over(1);
        let (handed, answer) = delivery();
        let taken = std::thread::spawn(move || hand(handoff, handed));
        assert!(taken.join().unwrap());
        assert!(app.waits_for_the_browser(), "nothing turned yet");
        let turned = tokio::time::timeout(limit, async {
            while app.waits_for_the_browser() {
                driver.step(Duration::from_secs(5)).await;
                app.after(&mut driver).await;
            }
        });
        assert!(
            turned.await.is_ok(),
            "the delivery did not reach the screen"
        );
        assert!(matches!(answer.try_recv(), Ok(Err(_))), "the tab is told");
        // The hand-off is over: no countdown, and no wake.
        assert_eq!(pending(&driver), None);

        // A DELIVERY FOR A TERMINAL WHOSE SCREEN IS GONE is dropped at its next turn: that tab's verdict
        // is nobody's.
        app.signin = None;
        let (handed, answer) = delivery();
        assert!(driver.hand_over(1)(handoff, handed));
        driver.step(Duration::from_secs(5)).await;
        app.after(&mut driver).await;
        assert_eq!(
            answer.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );

        // THE WAIT IS CANCELLED WITH A KEY while it counts down: the wake goes with the countdown, at
        // the key.
        let (screen, _) = SignIn::waiting_for_a_test(far());
        app.signin = Some(screen);
        app.after(&mut driver).await;
        assert!(pending(&driver).is_some());
        press(&mut app, &mut driver, &["Esc"]);
        assert!(!app.waits_for_the_browser());
        assert_eq!(
            pending(&driver),
            None,
            "no countdown, and its wake is pending"
        );
        // And a countdown that is gone at a turn of the loop (the screen was taken away).
        let (screen, _) = SignIn::waiting_for_a_test(far());
        app.signin = Some(screen);
        app.after(&mut driver).await;
        assert!(pending(&driver).is_some());
        app.signin = None;
        app.after(&mut driver).await;
        assert_eq!(pending(&driver), None);
    }

    /// WITH NOTHING HAPPENING, THE LOOP OF AN ATTENDED TERMINAL DOES NOT
    /// TURN. It waits for the terminal's events and for its session's
    /// step, which ends when something came or at a time somebody set;
    /// it has no clock of its own. Seen as the loop's task: nothing wakes
    /// it while nobody touches the terminal, and the key that leaves ends
    /// it. (A terminal whose session runs in its own process, on its
    /// home screen; its screen goes to a buffer.)
    ///
    /// FAULTS CAUGHT: a limit of the loop's own on its step (as it was:
    /// 250 ms); the step's limit cut to a second.
    #[tokio::test]
    async fn the_loop_of_an_attended_terminal_does_not_turn_while_nothing_happens() {
        use crate::driver::tests::{another_process_writes_the_session, at_rest, Polled};
        let (mut driver, _plugin, home) = a_driver("tui-loop-rest", false);
        another_process_writes_the_session(&home, Some("alice"));
        driver.attend();
        let mut seat = Seat::local(driver, None, Vec::new(), "psibase.test", (100, 30)).unwrap();
        let (terminal, mut events) = tokio::sync::mpsc::unbounded_channel();
        let (looped, polls) = Polled::of(async move {
            let mut out = Vec::new();
            let outcome = attended(&mut seat, &mut events, &mut out).await;
            outcome.map(|_| out)
        });
        let outside = async {
            let looped = tokio::task::spawn_local(looped);
            // NOBODY TOUCHES THE TERMINAL: its loop comes to rest, and nothing wakes it.
            assert!(at_rest(&polls).await, "the loop turns with nothing to do");
            // The key that leaves (Ctrl-Q) wakes it and ends it; what it painted was the screen.
            let leave = ct::KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
            terminal.send(ct::Event::Key(leave)).unwrap();
            let painted = tokio::time::timeout(Duration::from_secs(10), looped)
                .await
                .expect("the loop did not end at the key that leaves")
                .unwrap()
                .unwrap();
            assert!(!painted.is_empty(), "nothing was painted");
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A TERMINAL'S STEP WITH NOTHING TO DO LASTS AS LONG AS ITS CALLER
    /// SAID: it is cut short by no second of its own. (That second stood
    /// in for a deadline `Driver::step` did not compute with a question
    /// open; it computes it now.)
    ///
    /// FAULT CAUGHT: the step's limit cut to a second.
    #[tokio::test]
    async fn a_terminals_step_with_nothing_to_do_lasts_as_long_as_its_caller_said() {
        let (mut driver, _plugin, _home) = a_driver("tui-step-limit", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = App::new(&mut driver, 1, false, Vec::new(), "psibase.test", (100, 30));
        app.after(&mut driver).await;
        let (began, limit) = (Instant::now(), Duration::from_millis(1500));
        assert!(!app.step(&mut driver, limit).await);
        assert!(
            began.elapsed() >= limit,
            "the step ended by itself after {:?}",
            began.elapsed()
        );
    }

    /// A TERMINAL WHOSE SESSION RUNS IN ITS OWN PROCESS (`--private`,
    /// nobody signed in, a second view) LEARNS THAT ANOTHER PROCESS
    /// CHANGED THE HOME'S SESSION WHEN ITS PERSON NEXT DOES SOMETHING, a
    /// key or a press of the pointer, AND NOT BY TIME. Nobody tells such a
    /// process, and it reads the file on no clock. What was pressed goes
    /// nowhere: the whole screen says what the home is now.
    ///
    /// FAULTS CAUGHT: the file read as time passes (once a second, as it
    /// was); a key, or a press, at which nothing is read.
    #[tokio::test]
    async fn a_terminal_with_a_broker_of_its_own_reads_the_homes_session_at_its_persons_next_key_and_on_no_clock(
    ) {
        let key = |code: &str| Key {
            code: code.to_string(),
            ..Key::default()
        };
        let signed_out = "clpsi: this home is now signed out (changed in another terminal).";
        let terminal = |name: &str| {
            let (mut driver, _plugin, home) = a_driver(name, false);
            another_process_writes_the_session(&home, Some("alice"));
            driver.attend();
            let seat = Seat::local(driver, None, Vec::new(), "psibase.test", (100, 30)).unwrap();
            (seat, home)
        };
        // ANOTHER PROCESS SIGNS THE HOME OUT, and nobody touches this terminal. Its loop turns, for
        // longer than the second after which the file was read before: nothing is read, nothing is said.
        let (mut seat, home) = terminal("tui-session-key");
        another_process_writes_the_session(&home, None);
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(1300) {
            seat.step(Duration::from_millis(100)).await;
        }
        assert!(
            !seat
                .grid()
                .to_text()
                .contains("changed in another terminal"),
            "the file was read with no key pressed: {}",
            seat.grid().to_text()
        );
        // THE PERSON PRESSES A KEY: the file is read before the key goes anywhere, and the whole screen
        // says what the home is now. The session is not over: its person says when (Enter, later).
        seat.key(key("Enter"));
        let text = seat.grid().to_text();
        assert!(text.contains(signed_out), "{text}");
        assert!(
            text.contains("Press Enter to continue signed out."),
            "{text}"
        );
        assert!(seat.over().is_none());

        // The same at A PRESS OF THE POINTER.
        let (mut seat, home) = terminal("tui-session-press");
        another_process_writes_the_session(&home, None);
        seat.mouse("down", 3, 3);
        let text = seat.grid().to_text();
        assert!(text.contains(signed_out), "{text}");

        // AND WHERE THE FILE SAYS WHAT IT SAID, a key is a key: nothing is said.
        let (mut seat, _home) = terminal("tui-session-same");
        seat.key(key("Down"));
        let text = seat.grid().to_text();
        assert!(!text.contains("changed in another terminal"), "{text}");
    }

    /// THE SETTINGS SCREEN IS THE CLIENT'S OWN, reached from the person's
    /// place on clpsi's own list with `t`: the bar names it, it shows what
    /// is kept, EVERY KEY AND PRESS IS ITS OWN (none reaches the list
    /// behind it), a choice made in it is written, and Esc, the home key or
    /// a press on the bar's `clpsi` leads back. A view presented for a
    /// decision takes its place.
    #[test]
    fn t_on_clpsis_own_list_brings_up_the_settings_screen_and_esc_or_the_home_key_leads_back() {
        use crate::settings::tests::{alices_of, vector, AUTO, DARK};
        let mut alice = alices_of("tui-settings", true);
        alice.keeps(DARK);
        // (One app on the list, its view open already: a key or a press that reached the list behind
        // would bring it to the front, and no network is needed for that.)
        alice.driver.open_view(1, "shop", Box::new(Fake::default()));
        let mut app = App::new(
            &mut alice.driver,
            1,
            false,
            vec!["shop".to_string()],
            "psibase.test",
            (160, 24),
        );
        app.open.push("shop".to_string());
        let text = |app: &App, driver: &Driver| app.grid(driver).to_text();
        let bar = |text: &str| text.lines().next().unwrap_or_default().to_string();
        // The home screen says the key, in the person's place.
        let home = text(&app, &alice.driver);
        assert!(
            home.contains("u switch account   t settings   o sign out"),
            "{home}"
        );
        press(&mut app, &mut alice.driver, &["t"]);
        let shown = text(&app, &alice.driver);
        assert!(
            bar(&shown).contains("clpsi  settings │ alice")
                && shown.contains("appearance: Dark")
                && shown.contains("↑↓ or a number, then Enter: choose")
                && shown.contains("Esc back"),
            "{shown}"
        );
        // EVERY KEY AND PRESS IS THE SCREEN'S: `q` does not leave clpsi, a number opens no app (here it
        // marks what is chosen already), and a press where the list behind has its row opens nothing.
        let (vx, vy, _, _) = screen::view_region(160, 24);
        press(&mut app, &mut alice.driver, &["q", "1"]);
        app.mouse(&mut alice.driver, "down", vx + 4, vy + HOME_FIRST_ROW);
        assert_eq!(
            (alice.driver.terminal(1).quit, app.front.clone()),
            (false, None)
        );
        // A choice made here is written, and the line is the new one.
        press(&mut app, &mut alice.driver, &["Down", "Enter"]);
        let shown = text(&app, &alice.driver);
        assert!(
            shown.contains("appearance: Auto") && alice.kept() == Ok(vector(AUTO)),
            "{shown}"
        );
        // Esc leads back to the list; so do the home key and a press on the bar's `clpsi`.
        press(&mut app, &mut alice.driver, &["Esc"]);
        let after_esc = text(&app, &alice.driver);
        press(&mut app, &mut alice.driver, &["t", "F1"]);
        let after_home = text(&app, &alice.driver);
        press(&mut app, &mut alice.driver, &["t"]);
        let (clpsi, _, _) = screen::bar_regions("settings", "alice", "psibase.test");
        app.mouse(&mut alice.driver, "down", clpsi.start, 0);
        let after_press = text(&app, &alice.driver);
        assert!(
            bar(&after_esc).contains("clpsi  home") && after_esc.contains("Your apps"),
            "{after_esc}"
        );
        assert_eq!(
            (after_home == after_esc, after_press == after_esc),
            (true, true),
            "{after_home}\n{after_press}"
        );
        // The bar's own regions are where the bar is drawn while this screen is shown: a press on the
        // account's last cell is the sign-in screen's, as from any other place.
        press(&mut app, &mut alice.driver, &["t"]);
        let (_, _, account) = screen::bar_regions("settings", "alice", "psibase.test");
        app.mouse(&mut alice.driver, "down", account.end - 1, 0);
        assert!(app.signin.take().is_some());
        press(&mut app, &mut alice.driver, &["Esc"]);
        // A view presented for a decision takes the screen's place: the person is taken to that view,
        // and what the screen had asked for (it has not come yet) is kept for nobody when it comes.
        alice.home.takes_its_time();
        press(&mut app, &mut alice.driver, &["t"]);
        alice
            .driver
            .terminal(1)
            .presentations
            .push_back(psibase_broker::Presentation {
                app: "shop".to_string(),
                route: "decide".to_string(),
                request: "r1".to_string(),
                asker: "home".to_string(),
                origin: "home".to_string(),
            });
        app.settle(&mut alice.driver);
        let presented = text(&app, &alice.driver);
        assert!(
            presented.contains("You are now in shop") && !presented.contains("appearance:"),
            "{presented}"
        );
        alice.home.answers(&mut alice.driver);
        assert_eq!(alice.driver.own_waiting(), (0, 0));
    }

    /// A CHOICE MADE WITH ENTER IS THE TERMINAL'S, NOT THE SCREEN'S: the
    /// screen left while the write is on its way, the terminal's loop
    /// carries the choice to its end. An end that is good says nothing. AN
    /// END THAT IS BAD IS SAID ON THE BAR, where the client's own sentences
    /// are said, in the sentence the screen would have shown. It stays
    /// there while the screen is looked at again, and a choice made after
    /// it takes it off.
    #[test]
    fn a_choice_whose_screen_was_left_ends_in_the_terminals_loop_and_a_bad_end_is_said_on_the_bar()
    {
        use crate::settings::tests::{alices_of, vector, DARK, LIGHT, NO_FOLDER_SAID};
        let mut alice = alices_of("tui-settings-left", true);
        alice.keeps(DARK);
        let mut app = App::new(
            &mut alice.driver,
            1,
            false,
            Vec::new(),
            "psibase.test",
            (300, 24),
        );
        let bar = |app: &App, driver: &Driver| {
            let text = app.grid(driver).to_text();
            text.lines().next().unwrap_or_default().to_string()
        };
        // Light is chosen, and the screen is left while Home takes its time over the write.
        press(&mut app, &mut alice.driver, &["t", "3"]);
        alice.home.takes_its_time();
        press(&mut app, &mut alice.driver, &["Enter", "Esc"]);
        let left = bar(&app, &alice.driver);
        // It is written with nobody at the screen: nothing is said.
        alice.home.answers(&mut alice.driver);
        app.settle(&mut alice.driver);
        assert_eq!(
            (
                left.contains("clpsi  home │ alice"),
                bar(&app, &alice.driver).contains('✉'),
                alice.kept()
            ),
            (true, false, Ok(vector(LIGHT)))
        );
        // Dark is chosen, the screen is left, and Home refuses the write: the bar says so, in the
        // sentence the screen would have shown.
        press(&mut app, &mut alice.driver, &["t", "1"]);
        alice.home.takes_its_time();
        alice.home.refuses_a_write(Some(NO_FOLDER_SAID));
        press(&mut app, &mut alice.driver, &["Enter", "Esc"]);
        alice.home.answers(&mut alice.driver);
        app.settle(&mut alice.driver);
        let said = "✉ settings: not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";
        let refused = bar(&app, &alice.driver);
        // It stays while the screen is looked at again, and a choice made then takes it off (Home
        // writes now).
        press(&mut app, &mut alice.driver, &["t"]);
        let looked = bar(&app, &alice.driver);
        alice.home.refuses_a_write(None);
        press(&mut app, &mut alice.driver, &["1", "Enter"]);
        assert_eq!(
            (
                refused.contains(said),
                looked.contains(said),
                bar(&app, &alice.driver).contains('✉'),
                alice.kept()
            ),
            (true, true, false, Ok(vector(DARK)))
        );
    }

    /// CLPSI LEFT WHILE A CHOICE IS ON ITS WAY: the session is not over
    /// until the choice is at its end. Meanwhile the whole screen says what
    /// is waited for and how to leave without waiting, and NOBODY IS AT
    /// THE TERMINAL ANY MORE: nothing typed goes anywhere, a question that
    /// is open at it is answered as a terminal that has gone answers it,
    /// and a view that is to be presented at it is not. When the choice is
    /// written the session is over, and nothing is left to say.
    #[test]
    fn a_terminal_left_with_a_choice_on_its_way_is_over_when_the_choice_is_at_its_end() {
        use crate::settings::tests::{alices_of, vector, DARK, LIGHT};
        use psibase_client_plugin::envelope::ERROR;
        let mut alice = alices_of("tui-settings-quit", true);
        alice.keeps(DARK);
        let view = Fake::default();
        alice.driver.open_view(1, "shop", Box::new(view.clone()));
        let mut app = App::new(
            &mut alice.driver,
            1,
            false,
            vec!["shop".to_string()],
            "psibase.test",
            (160, 24),
        );
        app.open.push("shop".to_string());
        press(&mut app, &mut alice.driver, &["t", "3"]);
        alice.home.takes_its_time();
        // Light is chosen, the screen is left, and `q` on the list leaves clpsi: not yet.
        press(&mut app, &mut alice.driver, &["Enter", "Esc", "q"]);
        let waiting = app.grid(&alice.driver).to_text();
        assert!(
            !app.over(&alice.driver)
                && waiting.contains(
                    "clpsi: the appearance you chose (Light) is being written to your settings."
                )
                && waiting.contains("clpsi leaves when it is written.")
                && waiting.contains("Ctrl-C leaves now: the choice may then not be written."),
            "{waiting}"
        );
        // NOTHING TYPED GOES ANYWHERE: `t` brings no screen up, a number and a press on the list's
        // row open no app.
        let (vx, vy, _, _) = screen::view_region(160, 24);
        press(&mut app, &mut alice.driver, &["t", "1"]);
        app.mouse(&mut alice.driver, "down", vx + 4, vy + HOME_FIRST_ROW);
        assert_eq!(
            (
                app.settings.shown(),
                app.front.clone(),
                app.grid(&alice.driver).to_text() == waiting
            ),
            (false, None, true)
        );
        // A QUESTION THAT COMES UP AT IT is answered as a terminal that has gone answers it, and A
        // VIEW THAT IS TO BE PRESENTED AT IT is not presented: the wait is for the choice alone.
        let serving = the_view_asks(&mut alice.driver, &alice.shop, &view, 1);
        let question = host::Question {
            title: "Really?".to_string(),
            text: "buy it".to_string(),
            choices: vec!["Yes".to_string(), "No".to_string()],
        };
        asks_host(
            &mut alice.driver,
            &alice.shop,
            "shop",
            Some(serving),
            20,
            "ask",
            &(question,),
        );
        let asked = alice.driver.question(1).is_some();
        alice
            .driver
            .terminal(1)
            .presentations
            .push_back(psibase_broker::Presentation {
                app: "shop".to_string(),
                route: "decide".to_string(),
                request: "r1".to_string(),
                asker: "home".to_string(),
                origin: "home".to_string(),
            });
        app.settle(&mut alice.driver);
        let answered: Vec<String> = alice
            .shop
            .replies(20)
            .into_iter()
            .map(|(method, _)| method)
            .collect();
        assert_eq!(
            (
                asked,
                alice.driver.question(1).is_none(),
                answered,
                app.presenting.is_none(),
                app.over(&alice.driver)
            ),
            (true, true, vec![ERROR.to_string()], true, false)
        );
        // THE CHOICE IS WRITTEN: the session is over, as the person's `q` said, and nothing is
        // left to say.
        alice.home.answers(&mut alice.driver);
        app.settle(&mut alice.driver);
        assert_eq!(
            (
                app.over(&alice.driver),
                app.last_words(),
                alice.kept(),
                matches!(app.outcome(&mut alice.driver), Outcome::Quit)
            ),
            (true, None, Ok(vector(LIGHT)), true)
        );
    }

    /// A CHOICE THAT ENDS BADLY WHILE CLPSI IS BEING LEFT has no frame to
    /// be said on: the sentence the screen would have shown is kept for the
    /// plain terminal, once, and the bar is not made to say it. And NOBODY
    /// IS KEPT WHO WILL NOT WAIT: the person's word said again ends the
    /// session now, while a terminal that is merely gone says nothing
    /// twice. With no choice on its way a terminal leaves at once.
    #[test]
    fn a_bad_end_while_clpsi_is_left_is_for_the_plain_terminal_and_who_will_not_wait_is_not_kept() {
        use crate::settings::tests::{alices_of, DARK, NO_FOLDER_SAID};
        let terminal = |name: &str| {
            let mut alice = alices_of(name, true);
            alice.keeps(DARK);
            let app = App::new(
                &mut alice.driver,
                1,
                false,
                Vec::new(),
                "psibase.test",
                (160, 24),
            );
            (alice, app)
        };
        // Light is chosen, and the person leaves (their own word: Ctrl-C) with the settings screen
        // still shown. Home refuses the write.
        let (mut alice, mut app) = terminal("tui-settings-leaving-bad");
        press(&mut app, &mut alice.driver, &["t", "3"]);
        alice.home.takes_its_time();
        alice.home.refuses_a_write(Some(NO_FOLDER_SAID));
        press(&mut app, &mut alice.driver, &["Enter"]);
        let first = app.leaves(&mut alice.driver, true);
        app.settle(&mut alice.driver);
        let shown = app.settings.shown();
        alice.home.answers(&mut alice.driver);
        app.settle(&mut alice.driver);
        assert_eq!(
            (
                first,
                shown,
                app.over(&alice.driver),
                app.last_words().as_deref(),
                app.last_words(),
                app.notice.as_str()
            ),
            (
                false,
                false,
                true,
                Some("not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again"),
                None,
                ""
            )
        );
        // The person's word said again: over now. A terminal that is gone says nothing twice.
        let mut said = Vec::new();
        for words in [[true, true], [false, false], [false, true]] {
            let (mut alice, mut app) = terminal(&format!("tui-settings-leaving-{}", said.len()));
            press(&mut app, &mut alice.driver, &["t", "3"]);
            alice.home.takes_its_time();
            press(&mut app, &mut alice.driver, &["Enter"]);
            said.push(words.map(|word| app.leaves(&mut alice.driver, word)));
        }
        // With no choice on its way: at once, by the person's word or because the terminal is gone.
        let (mut alice, mut app) = terminal("tui-settings-leaving-nothing");
        let (mut other, mut gone) = terminal("tui-settings-gone-nothing");
        assert_eq!(
            (
                said,
                app.leaves(&mut alice.driver, true),
                gone.leaves(&mut other.driver, false)
            ),
            (
                vec![[false, true], [false, false], [false, true]],
                true,
                true
            )
        );
    }

    /// A terminal whose session runs in its own process, alice signed in,
    /// Home's plugin played and keeping Dark; on its settings screen Light
    /// is marked, and Home takes its time from now on.
    fn a_local_terminal_about_to_choose(
        name: &str,
    ) -> (
        Seat,
        crate::settings::tests::PlayedHome,
        crate::driver::tests::OwnHome,
    ) {
        use crate::settings::tests::{alices_of, DARK};
        let alice = alices_of(name, false);
        alice.keeps(DARK);
        let (mut driver, home, dir) = alice.parts();
        driver.attend();
        let mut seat = Seat::local(driver, None, Vec::new(), "psibase.test", (160, 24)).unwrap();
        if let Seat::Local(app, driver) = &mut seat {
            press(app, driver, &["t", "3"]);
        }
        home.takes_its_time();
        (seat, home, dir)
    }

    /// THE KEY THAT LEAVES, WITH A CHOICE ON ITS WAY (a terminal whose
    /// session runs in its own process): the session does not end at the
    /// key, and the whole screen says what is waited for. When the choice
    /// is at its end the session is over; AN END THAT IS BAD IS SAID ON THE
    /// PLAIN TERMINAL, in the sentence the screen would have shown, once.
    #[tokio::test]
    async fn the_key_that_leaves_waits_for_a_choice_on_its_way_and_a_bad_end_is_said_on_the_plain_terminal(
    ) {
        use crate::settings::tests::NO_FOLDER_SAID;
        let (mut seat, home, _dir) = a_local_terminal_about_to_choose("tui-settings-key-leaves");
        home.refuses_a_write(Some(NO_FOLDER_SAID));
        if let Seat::Local(app, driver) = &mut seat {
            press(app, driver, &["Enter"]);
        }
        let first = seat.leaving().is_none();
        let waits = seat.over().is_none()
            && seat
                .grid()
                .to_text()
                .contains("clpsi leaves when it is written.");
        // Home answers (it refuses): the session is over at the loop's next turn.
        if let Seat::Local(_, driver) = &mut seat {
            home.answers(driver);
        }
        seat.step(Duration::from_millis(20)).await;
        let ended = matches!(seat.over(), Some(Outcome::Quit));
        let mut plain = Vec::new();
        said_at_the_end(&mut seat, &mut plain);
        said_at_the_end(&mut seat, &mut plain);
        assert_eq!(
            (first, waits, ended, String::from_utf8(plain).unwrap().as_str()),
            (
                true,
                true,
                true,
                "clpsi: settings: not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again\n"
            )
        );
    }

    /// THE WAIT FOR A CHOICE ON ITS WAY HAS AN END. A terminal that is gone
    /// (or a script at its end) waits for the choice's end and for nothing
    /// else; a write that Home never answers ends with the broker's time
    /// for a module's answer, and then the session is over and the bad end
    /// is the plain terminal's to say.
    #[tokio::test]
    async fn the_wait_of_a_terminal_that_is_gone_ends_with_the_brokers_time_for_an_answer() {
        use psibase_broker::broker::REQUEST_TIMEOUT_MS;
        let (mut seat, _home, _dir) = a_local_terminal_about_to_choose("tui-settings-gone");
        if let Seat::Local(app, driver) = &mut seat {
            press(app, driver, &["Enter"]);
            // (Home does not answer, and the broker's time for its answer is over.)
            driver.time_passes(REQUEST_TIMEOUT_MS + 1);
        }
        let ended = tokio::time::timeout(Duration::from_secs(20), seat.gone()).await;
        let mut plain = Vec::new();
        said_at_the_end(&mut seat, &mut plain);
        assert_eq!(
            (
                matches!(ended, Ok(Outcome::Quit)),
                String::from_utf8(plain).unwrap().as_str()
            ),
            (true, "clpsi: settings: timed out\n")
        );
    }

    /// THE LOOP OF AN ATTENDED TERMINAL GOES ON AFTER THE KEY THAT LEAVES
    /// WHILE A CHOICE IS ON ITS WAY: it paints what is waited for, and
    /// waits. THE KEY AGAIN ends it now: nobody is kept who will not wait.
    #[tokio::test]
    async fn the_loop_goes_on_after_the_key_that_leaves_while_a_choice_is_on_its_way_and_ends_at_the_key_again(
    ) {
        use std::cell::RefCell;
        use std::rc::Rc;
        /// What the loop painted, seen from outside it.
        struct Painted(Rc<RefCell<Vec<u8>>>);
        impl Write for Painted {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.borrow_mut().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (mut seat, _home, _dir) = a_local_terminal_about_to_choose("tui-settings-loop");
        if let Seat::Local(app, driver) = &mut seat {
            press(app, driver, &["Enter"]);
        }
        let (terminal, mut events) = tokio::sync::mpsc::unbounded_channel();
        let painted = Rc::new(RefCell::new(Vec::new()));
        let mut out = Painted(painted.clone());
        let looped = async move { attended(&mut seat, &mut events, &mut out).await };
        let leave = || ct::Event::Key(ct::KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        let outside = async {
            let looped = tokio::task::spawn_local(looped);
            // The key that leaves: the loop paints what it waits for, and has not ended.
            terminal.send(leave()).unwrap();
            let says = "clpsi leaves when it is written.";
            let shown = tokio::time::timeout(Duration::from_secs(10), async {
                while !String::from_utf8_lossy(&painted.borrow()).contains(says) {
                    tokio::task::yield_now().await;
                }
            });
            let waits = shown.await.is_ok() && !looped.is_finished();
            // The key again: it ends now.
            terminal.send(leave()).unwrap();
            let ended = tokio::time::timeout(Duration::from_secs(10), looped).await;
            assert_eq!(
                (waits, matches!(ended, Ok(Ok(Ok(Outcome::Quit))))),
                (true, true)
            );
        };
        tokio::task::LocalSet::new().run_until(outside).await;
    }

    /// A VIEW ASKS FOR THE SETTINGS SCREEN (`settings`: the landing page's
    /// `t`). The client hears it ONLY FROM THE VIEW THE PERSON IS IN, AND
    /// ONLY AFTER A KEY THEY GAVE THAT VIEW: what another view asked, and
    /// what a view asks of itself, is dropped and not kept for later.
    /// Asked for again it is the one screen, and once that is left nothing
    /// brings another but a key of the person's: a view in a loop cannot
    /// keep the screen coming back. And the view is told NOTHING of it: not
    /// that the screen came up, none of its keys, not what was chosen, not
    /// that it was left.
    #[test]
    fn a_view_brings_up_the_settings_screen_only_in_front_after_a_key_once_and_is_told_nothing() {
        use crate::settings::tests::{alices_of, read, vector, DARK, LIGHT};
        use psibase_client_plugin::envelope::HOST;
        let mut alice = alices_of("tui-settings-asked", true);
        alice.keeps(DARK);
        let (shop, bank) = (Fake::default(), Fake::default());
        alice.driver.open_view(1, "shop", Box::new(shop.clone()));
        alice.driver.open_view(1, "bank", Box::new(bank.clone()));
        let listed = vec!["shop".to_string(), "bank".to_string()];
        let mut app = App::new(
            &mut alice.driver,
            1,
            false,
            listed.clone(),
            "psibase.test",
            (160, 24),
        );
        app.open = listed;
        app.front = Some("shop".to_string());
        app.settle(&mut alice.driver);
        // What the client's bar says is in front, and for whom.
        let bar = |app: &App, driver: &Driver| {
            let text = app.grid(driver).to_text();
            let first = text.lines().next().unwrap_or_default().trim();
            first.trim_end_matches(" @ psibase.test").to_string()
        };
        // The view will ask for the settings screen, `times` times, when it is next told anything.
        fn will_ask(view: &Fake, times: usize) {
            for _ in 0..times {
                view.will_send(HOST, 0, "settings", b"");
            }
        }
        // The view asks OF ITSELF: it is told something that is no key of the person's.
        fn asks(app: &mut App, driver: &mut Driver, view: &Fake, name: &str) {
            will_ask(view, 1);
            driver.tell_view(1, name, "poke", vec![]);
            app.settle(driver);
        }
        // A press on the bar's `clpsi`: the home key, by the pointer.
        fn bar_pressed(app: &mut App, driver: &mut Driver) {
            let name = app.bar_name();
            let (home, _, _) = screen::bar_regions(&name, "alice", "psibase.test");
            app.mouse(driver, "down", home.start, 0);
        }

        // NOT IN FRONT: a view behind asks while the person's key goes to the one in front. Nothing
        // comes up, nothing is read, and nothing is kept for when that view is in front and is
        // given a key.
        will_ask(&bank, 1);
        alice.driver.tell_view(1, "bank", "poke", vec![]);
        press(&mut app, &mut alice.driver, &["x"]);
        let behind = bar(&app, &alice.driver);
        app.open(&mut alice.driver, "bank").unwrap();
        press(&mut app, &mut alice.driver, &["x"]);
        let later = bar(&app, &alice.driver);
        assert_eq!(
            (behind.as_str(), later.as_str(), alice.home.asked()),
            (
                "clpsi  shop │ alice",
                "clpsi  bank │ alice",
                Vec::<String>::new()
            )
        );

        // OF ITSELF: the key this view was given counts no more once the person did anything else.
        // They went home and back with the home key, and then by a press on the bar: what the view
        // asks after either brings nothing up.
        press(&mut app, &mut alice.driver, &["F1", "F1"]);
        asks(&mut app, &mut alice.driver, &bank, "bank");
        let after_the_home_key = bar(&app, &alice.driver);
        press(&mut app, &mut alice.driver, &["x"]);
        bar_pressed(&mut app, &mut alice.driver);
        bar_pressed(&mut app, &mut alice.driver);
        asks(&mut app, &mut alice.driver, &bank, "bank");
        assert_eq!(
            (
                after_the_home_key.as_str(),
                bar(&app, &alice.driver).as_str(),
                alice.home.asked()
            ),
            (
                "clpsi  bank │ alice",
                "clpsi  bank │ alice",
                Vec::<String>::new()
            )
        );

        // AFTER A KEY THE PERSON GAVE IT the screen comes up. ASKED FOR AGAIN, in the same turn or
        // while it is shown, it is the one screen: what is kept was read once.
        let heard = bank.got().len();
        will_ask(&bank, 3);
        press(&mut app, &mut alice.driver, &["t"]);
        asks(&mut app, &mut alice.driver, &bank, "bank");
        press(&mut app, &mut alice.driver, &["3"]);
        let shown = app.grid(&alice.driver).to_text();
        assert!(
            shown.contains("clpsi  settings │ alice") && shown.contains("▸ 3  Light"),
            "{shown}"
        );
        assert_eq!(alice.home.asked(), read(1));

        // THE VIEW IS TOLD NOTHING: not that the screen came up, none of its keys, not what was
        // chosen, not that the screen was left: it heard the one key the person gave it and this
        // test's poke, and no more. Esc leads back to it.
        press(&mut app, &mut alice.driver, &["Enter", "Esc"]);
        let told: Vec<String> = bank
            .got()
            .iter()
            .skip(heard)
            .map(|told| told.method.clone())
            .collect();
        // IN A LOOP: the screen was left, and the view asks again of itself. Nothing comes up.
        asks(&mut app, &mut alice.driver, &bank, "bank");
        assert_eq!(
            (
                bar(&app, &alice.driver).as_str(),
                told,
                alice.kept() == Ok(vector(LIGHT))
            ),
            (
                "clpsi  bank │ alice",
                vec!["key".to_string(), "poke".to_string()],
                true
            )
        );

        // NOT UNDER THE CLIENT'S OWN SIGN-IN SCREEN: the view asked for both with the one key; the
        // sign-in screen comes up, and the settings are not there when it is left.
        alice.driver.terminal(1).sign_in_request = Some(String::new());
        will_ask(&bank, 1);
        press(&mut app, &mut alice.driver, &["x"]);
        let signing_in = app.signin.take().is_some();
        assert_eq!(
            (signing_in, bar(&app, &alice.driver).as_str()),
            (true, "clpsi  bank │ alice")
        );

        // A SCREEN THAT A VIEW BROUGHT UP FOR A DECISION TOOK THE PLACE OF IS OVER: the decision is
        // made with no key of the person's, and what the view behind asks of itself after it brings
        // nothing back.
        let decision = |request: &str| psibase_broker::Presentation {
            app: "shop".to_string(),
            route: "decide".to_string(),
            request: request.to_string(),
            asker: "home".to_string(),
            origin: "home".to_string(),
        };
        will_ask(&bank, 1);
        press(&mut app, &mut alice.driver, &["t"]);
        let asked_for = bar(&app, &alice.driver);
        let terminal = alice.driver.terminal(1);
        terminal.presentations.push_back(decision("r1"));
        app.settle(&mut alice.driver);
        alice.driver.terminal(1).dismissed.push_back(decision("r1"));
        app.settle(&mut alice.driver);
        asks(&mut app, &mut alice.driver, &bank, "bank");
        assert_eq!(
            (asked_for.as_str(), bar(&app, &alice.driver).as_str()),
            ("clpsi  settings │ alice", "clpsi  bank │ alice")
        );

        // NOT FROM A VIEW BROUGHT UP FOR ANOTHER APP'S DECISION, whatever key it is given: the
        // person is there to decide.
        alice
            .driver
            .terminal(1)
            .presentations
            .push_back(decision("r2"));
        app.settle(&mut alice.driver);
        will_ask(&shop, 1);
        press(&mut app, &mut alice.driver, &["x"]);
        let presented = app.grid(&alice.driver).to_text();
        assert!(
            presented.contains("You are now in shop") && !presented.contains("appearance:"),
            "{presented}"
        );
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
}
