//! An app on the terminal: its view in its region, psicl's frame around it,
//! the keyboard and mouse to whoever they belong to.
//!
//! Interactive, on the real terminal with crossterm; or headless, for tests
//! and scripts: a list of keys in, the screen as text out.

use crate::driver::renewal::KeyTrial;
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
    /// the home screen. `trial`: as [`App::new`] has it.
    pub fn local(
        mut driver: Driver,
        first: Option<&str>,
        available: Vec<String>,
        trial: KeyTrial,
        network: &str,
        size: (u16, u16),
    ) -> Result<Seat> {
        let named = first.is_some();
        let mut app = App::new(&mut driver, 0, named, available, trial, network, size);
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

/// THE MOST REQUESTS ONE TERMINAL REMEMBERS AS LEFT UNDECIDED
/// ([`App::left`]): where one more is left, the oldest is forgotten.
const LEFT_MOST: usize = 64;

/// psicl on the terminal: the apps that are open (their plugins and views
/// all live), the one in front, and psicl's own frame around it. With no
/// app in front it shows its home: the apps there are, and who could sign
/// in.
///
/// It is ONE terminal's, and the driver it acts on is lent to it for each
/// thing it does: a psicl with a broker of its own has one of each; a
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
    /// Opened as `psicl <app>`: when its view is done, so is psicl.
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
    /// WHAT PSICL TELLS THE PERSON OF TRANSACTIONS APPS SENT IN THE
    /// BACKGROUND ([`crate::background::Told`]), the oldest first. The
    /// oldest is on the bars, in psicl's own colour, UNTIL THE PERSON LETS
    /// IT GO with the client's own key (F1 or Ctrl-G) or a press on the
    /// title bar; then the next is. Nothing else lets one go: not an app
    /// that comes to the front, not a view a plugin has presented, not an
    /// app's `notice`.
    told: std::collections::VecDeque<crate::background::Told>,
    /// A TRANSACTION SIGNED FOR THIS TERMINAL WAS SENT
    /// ([`crate::driver::Terminal::sent`]): the mark on the bar, before the
    /// account, from the end of its push UNTIL THE PERSON'S NEXT KEY OR
    /// PRESS. Nothing else takes it down: no clock and no count of turns
    /// (a person who looks up a minute later still finds it), and a later
    /// send leaves it up.
    sent: bool,
    /// A view that is in front because its plugin asked for it, for a
    /// decision about its app's data that another app's call needs; and
    /// what was in front before.
    presenting: Option<(psibase_broker::Presentation, Option<String>)>,
    /// Requests whose presentation the user left undecided, the oldest
    /// first: not brought up again in this run (they wait in their app).
    /// AT MOST [`LEFT_MOST`] ARE REMEMBERED. When one more is left the
    /// oldest is forgotten, and a forgotten one that its plugin presents
    /// again is shown again, as one this terminal never saw. What is
    /// remembered here comes from a plugin: it names the requests, and
    /// one is left each time another takes its place, with no key of the
    /// person's. So it has a most.
    left: std::collections::VecDeque<(String, String)>,
    /// THIS TERMINAL IS TAKING ITS PRESENTATIONS: the part of
    /// [`App::settle`] that shows them runs. A SETTLE THAT IS MADE
    /// MEANWHILE TAKES NONE, and bringing a view to the front makes one
    /// ([`App::open`] tells the view its size and settles). So one that
    /// is queued while a view is brought to the front stays for the
    /// terminal's next turn, as one that is queued after a view was told
    /// to present does. (Taken there, a view that has its plugin present
    /// a new request each time it is told its size has each of them
    /// opened and settled inside the one before, a level deeper each
    /// time, and nothing in the terminal's own code bounds the depth.)
    taking: bool,
    /// A BURST THIS TERMINAL CARRIED SINCE ITS LAST TURN BEGAN CARRIED
    /// SOMETHING ([`App::carry`]): in that turn, or at a key, a press or
    /// a new size it was given after it. What such a burst brought can
    /// lie where this terminal had looked before the burst, or for a
    /// terminal whose turn came before this one's. The loop that steps
    /// for this terminal asks ([`App::carried`]) and gives its next step
    /// no time to wait. EACH TURN SAYS IT ANEW ([`App::after`]): after a
    /// turn that carried nothing the next step has its whole time.
    carried: bool,
    network: String,
    size: (u16, u16),
    selected: usize,
    typed: String,
    /// The landing page's app (`psibase_client_plugin::card::LANDING`:
    /// `home`), where it is among the apps this client found a terminal
    /// view of: that view is then the terminal's home. It has no terminal
    /// view in this tree, so the terminal's home is psicl's own list.
    home: Option<String>,
    /// The client's own sign-in screen, while it is shown.
    signin: Option<crate::signin::SignIn>,
    /// The view the person's LAST key went to (a press on a region a view
    /// declared is that key): what lets that view, and no other, have an
    /// app opened or bring the client's sign-in screen up
    /// ([`App::heard`]). It is over with any other act of theirs (a key
    /// that went elsewhere, a press of the pointer) and when a view is
    /// brought up for a decision: what a view asks the client for of
    /// itself, on a clock or in a loop, brings neither up. (A view that
    /// is in front for a decision comes at its plugin's word, with no
    /// key of the person's: what the home key ends of those, and what it
    /// does not, is said at [`App::toggle_home`].)
    keyed: Option<String>,
    /// The app the user came home from: the home key, pressed at home,
    /// goes back to it.
    back: Option<String>,
    /// How many Esc in a row the view in front did nothing with.
    esc_idle: u8,
    /// The sign-in screen was brought up once because the key was replaced.
    key_replaced_shown: bool,
    /// The sign-in screen was brought up once because the network no
    /// longer takes the sign-in and it could not be renewed here.
    not_taken_shown: bool,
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
    /// `named`: an app was asked for by name (`psicl <app>`). `trial`:
    /// what the list `available` was made from says of the trial of the
    /// session's key, which is made here ([`Driver::check_key`]); no list
    /// was made: due.
    pub fn new(
        driver: &mut Driver,
        seat: SeatId,
        named: bool,
        available: Vec<String>,
        trial: KeyTrial,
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
        driver.check_key(trial);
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
            sent: false,
            presenting: None,
            left: std::collections::VecDeque::new(),
            taking: false,
            carried: false,
            network: network.to_string(),
            size,
            selected: 0,
            typed: String::new(),
            home,
            signin: None,
            keyed: None,
            back: None,
            esc_idle: 0,
            key_replaced_shown: false,
            not_taken_shown: false,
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

    /// The home screen's list ended before its last candidate, in the
    /// sign-in ([`Driver::with_a_view`]): its sentence, said on the frame
    /// once. (After [`App::first`]: an app that comes to the front takes
    /// what the frame said before it.)
    pub fn list_ended(&mut self, sentence: Option<String>) {
        if let Some(sentence) = sentence {
            self.notice = format!("not every app is listed: {sentence}");
        }
    }

    /// Brings an app to the front, starting its client plugin and its view
    /// if this is the first time. What was in front stays live behind it.
    pub fn open(&mut self, driver: &mut Driver, service: &str) -> Result<()> {
        self.open_as(driver, service, false)
    }

    /// [`App::open`]. `presented`: the app comes to the front for a
    /// decision its plugin asked for, and not by the person's own way
    /// there. The client's own frame for an app that cannot be shown
    /// says which keys lead back from it, and those differ: a view that
    /// is in front for a decision is left by the home key alone
    /// ([`App::key`]).
    fn open_as(&mut self, driver: &mut Driver, service: &str, presented: bool) -> Result<()> {
        if !self.open.iter().any(|open| open == service) {
            let modules = (|| -> Result<_> {
                let plugin = match driver.broker.has(service) {
                    true => None,
                    false => Some(driver.plugin(service)?.start()?),
                };
                Ok((plugin, driver.view(service)?.start()?))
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
                    // (The keys that lead back from here: where the app
                    // was brought up for a decision, Esc twice does not.)
                    let back = match presented {
                        true => "F1: back.",
                        false => "F1 (or Esc twice): back.",
                    };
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
                            about(service, "cannot be shown here"),
                            term::indexed(11),
                            term::style::BOLD,
                        ),
                        line(
                            3,
                            format!(
                                "This app's part for a terminal does not fit this psicl: {why}."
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
                        line(6, back.to_string(), term::indexed(8), 0),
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
            // (What its plugin tells its views is also psicl's to hear: a
            // notice is shown on the frame while the app is in the background.)
            driver.open_view(self.seat, service, Box::new(view));
            self.open.push(service.to_string());
            driver.terminal(self.seat).open_apps = self.open.clone();
        }
        self.front = Some(service.to_string());
        self.notice.clear();
        // Its view was opened or came to the front: a person looks at it.
        driver.view_front(self.seat, service);
        let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
        driver.tell_view(self.seat, service, "resize", psio::to_pssz(&(cols, rows)));
        self.settle(driver);
        Ok(())
    }

    /// Back to the landing page (the app that is home), or to psicl's own
    /// list where the network has none this client can show.
    fn go_home(&mut self, driver: &mut Driver) {
        self.front = None;
        if let Some(home) = self.home.clone() {
            if let Err(error) = self.open(driver, &home) {
                self.notice = not_opened(&home, &error);
                self.home = None;
            }
        }
    }

    /// Whether the landing page (or psicl's own list) is in front.
    fn at_home(&self) -> bool {
        self.front.is_none() || self.front == self.home
    }

    /// The home key (F1, Ctrl-G, a press on the bar's `psicl`): from an
    /// app to the landing page; from the landing page back to the app the
    /// user came from. It is the client's: no view is sent it. Pressed as
    /// a key where an app's view is in front for a decision, it ends,
    /// undecided, what that app has shown and what it has queued for this
    /// terminal at that moment ([`App::key`]: one that stays queued comes
    /// up in the key's own turn). What another app has queued comes up
    /// in its turn; with none the user is where they were. What the key
    /// does not end: an app whose plugin presents a NEW request each
    /// time one of its requests is ended undecided comes up again after
    /// it. (Not so the request that was shown: it is remembered as one
    /// the user left, and presented again under the same name it is
    /// ended again and is not shown. One that was over when the key
    /// came is only left: [`App::leave_presentation`].)
    fn toggle_home(&mut self, driver: &mut Driver) {
        self.esc_idle = 0;
        if self.at_home() {
            if let Some(back) = self.back.take() {
                if let Err(error) = self.open(driver, &back) {
                    self.notice = not_opened(&back, &error);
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

    /// What THE VIEW THAT IS HEARD asked for, of what views `asked` (each
    /// with what it asked for): an app to open, the sign-in screen.
    ///
    /// A view is heard only while it is the view in front AND the person's
    /// last key went to it ([`App::keyed`]), with no screen of the client's
    /// own over it: not its sign-in screen, not a question (which has the
    /// bars and every key), not the notice that the session moved. A VIEW
    /// BROUGHT UP FOR ANOTHER APP'S DECISION IS NEVER THE VIEW IN FRONT FOR
    /// THESE CALLS, whatever key it is given: the person is there to decide.
    /// Every other ask is dropped, and the view is told nothing either way.
    fn heard(&self, driver: &Driver, asked: Vec<(String, String)>) -> Option<String> {
        let front = self.front.as_ref()?;
        let heard = self.keyed.as_ref() == Some(front)
            && self.signin.is_none()
            && self.presenting.is_none()
            && self.moved.is_none()
            && driver.question(self.seat).is_none();
        asked
            .into_iter()
            .find(|(view, _)| heard && view == front)
            .map(|(_, what)| what)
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

    /// For a broker process: the key a locked vault has just taken in
    /// under the passphrase THIS terminal lent (on its sign-in screen).
    /// The terminal is told so and keeps that passphrase for the key.
    /// Once for each such key.
    pub fn keeps_key(&mut self) -> Option<String> {
        self.signin.as_mut().and_then(|signin| signin.keeps())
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
    /// process): a presentation it was shown is over, undecided (one
    /// that was over already is ended by nothing here), and what was
    /// the terminal's in the driver is dropped.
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

    /// ONE BURST OF THE DRIVER'S, CARRIED BY THIS TERMINAL
    /// ([`Driver::settle`]), and whether it carried anything is kept for
    /// the loop that steps for this terminal ([`App::carried`]). THE
    /// BURSTS OF THIS TERMINAL'S TURN GO THROUGH HERE: the one the turn
    /// begins with, and the ones inside it (a presentation ended, a view
    /// told to present or started again). TWO THAT THIS TERMINAL BRINGS
    /// ABOUT ARE NOT AMONG THEM: the one after a question its person
    /// answered ([`Driver::answer`]) and the one at its leaving
    /// ([`Driver::detach`]) are the driver's own, as is the one its
    /// step begins with, and set no mark. (A presentation such a one
    /// queues for a terminal is seen by what is queued:
    /// [`App::presentation_queued`].)
    fn carry(&mut self, driver: &mut Driver) {
        self.carried |= driver.burst().carried;
    }

    /// THIS TERMINAL ENDS A REQUEST UNDECIDED
    /// ([`Driver::presentation_undecided`]), AND THAT COUNTS AS SOMETHING
    /// CARRIED, whatever the burst after it carries. The end is for
    /// every terminal: one that shows the app's view for the request is
    /// told on a list its own turn reads, and where no caller waited for
    /// the request in the broker the burst after the end carries
    /// nothing. A terminal whose turn was before would then show a
    /// request that is over until something else comes. So the loop that
    /// steps for this terminal gives the next step no time to wait
    /// ([`App::carried`]), and every terminal has a turn. ONE SUCH STEP,
    /// as for a burst: the mark is the same, and each turn says it anew.
    /// THIS TERMINAL NEEDS NO TELLING OF AN END IT MADE: where its turn
    /// had taken the request the end is kept for it as for any terminal
    /// that took it, and is taken off its list here. (Left there, the
    /// request presented for this terminal anew before its next turn
    /// counts as one it holds still, which it does not.)
    fn undecided(&mut self, driver: &mut Driver, app: &str, request: &str) {
        driver.presentation_undecided(app, request);
        driver.terminal(self.seat).take_end(app, request);
        self.carried = true;
        self.carry(driver);
    }

    /// WHETHER A BURST THIS TERMINAL CARRIED SINCE ITS LAST TURN BEGAN
    /// CARRIED ANYTHING (a request this terminal ended undecided since
    /// then counts as that: [`App::undecided`]). BOTH LOOPS THAT STEP
    /// FOR A TERMINAL ASK THIS (the terminal's own, [`App::step`], and
    /// the broker process's, for each terminal attached:
    /// `crate::brokerd`), as they ask [`App::presentation_queued`], and
    /// give the driver's next step no time to wait where it is so:
    /// every terminal then has a turn in which it acts on what such a
    /// burst brought. Without it that lies until something else comes:
    /// the burst carried it to its end, so the driver's step finds
    /// nothing to carry and waits. WHAT THE MARK HOLDS: what the bursts
    /// of a terminal's own turn brought, for this terminal and for one
    /// whose turn was before. Of a burst that no turn carried it says
    /// nothing. ONE SUCH STEP: the turn after it says anew whether it
    /// carried anything, and where it did not the next step waits as
    /// long as its caller said. The driver is told nothing of it, and
    /// keeps nothing.
    pub fn carried(&self) -> bool {
        self.carried
    }

    pub fn settle(&mut self, driver: &mut Driver) {
        self.carry(driver);
        self.home_waited(driver);
        self.sync_chooser(driver);
        // An app sent a transaction in the background: what psicl tells the
        // person of each, kept for the bars.
        self.told.extend(driver.terminal(self.seat).acted.drain(..));
        // A transaction signed for this terminal was sent: the bar's mark,
        // kept here until the person's next key or press.
        if std::mem::take(&mut driver.terminal(self.seat).sent) {
            self.sent = true;
        }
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
        // A view asked the client for its sign-in screen, or to open an app
        // (`term::screen::Api::sign_in`, `open`). ONLY THE VIEW THE PERSON IS
        // IN IS HEARD, AND ONLY AFTER A KEY THEY GAVE IT ([`App::heard`]).
        // What any other view asked, and what a view asks of itself, is
        // dropped here, and nothing is kept for later.
        // ONE SIGN-IN SCREEN however often it is asked for: while one is
        // shown no view is heard, so what the person typed there stays, and
        // once it is left only a key of theirs brings another.
        let asked = std::mem::take(&mut driver.terminal(self.seat).sign_in_asked);
        if let Some(then) = self.heard(driver, asked) {
            let signin = self.sign_in_screen(driver, driver.accounts(), &then);
            self.signin = Some(signin);
        }
        // (Each ask is judged at its turn: with the sign-in screen just
        // brought up, nothing is opened under it.)
        let asked = std::mem::take(&mut driver.terminal(self.seat).open_asked);
        if let Some(app) = self.heard(driver, asked) {
            let known = driver.term(self.seat).listed.contains(&app)
                || self.home.as_deref() == Some(app.as_str());
            if !known {
                self.notice = about(&app, "has no view for a terminal");
            } else if let Err(error) = self.open(driver, &app) {
                self.notice = not_opened(&app, &error);
                self.go_home(driver);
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
        // The network no longer takes the sign-in, and it could not be
        // renewed here (the key is locked, and the driver asked nobody for
        // its passphrase; or the node does not take the token it gave at a
        // renewal): said on the frame, and the client's sign-in screen
        // comes up, where the person signs in again. Once: a person who
        // leaves the screen is not brought back to it by the next read.
        if std::mem::take(&mut driver.terminal(self.seat).sign_in_not_taken)
            && self.signin.is_none()
            && !self.not_taken_shown
        {
            self.not_taken_shown = true;
            self.notice = format!(
                "the network no longer takes {}'s sign-in: sign in again",
                driver.user
            );
            let signin = self
                .sign_in_screen(driver, driver.accounts(), "")
                .not_taken();
            self.signin = Some(signin);
        }
        // A module changed on the network. Its plugin was started again by
        // the driver; the view is started again here, so that it reads
        // everything anew (and is itself the new one, if it changed).
        while let Some((app, plugin)) = driver.terminal(self.seat).restarted.pop_front() {
            if !self.open.iter().any(|open| *open == app) {
                continue;
            }
            match driver.view(&app).and_then(|code| code.start()) {
                Ok(view) => {
                    driver.open_view(self.seat, &app, Box::new(view));
                    let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                    driver.tell_view(self.seat, &app, "resize", psio::to_pssz(&(cols, rows)));
                    self.carry(driver);
                    self.notice = about(
                        &app,
                        format_args!(
                            "was updated on the network: {} started again",
                            if plugin { "it was" } else { "its view was" }
                        ),
                    );
                }
                Err(error) => {
                    self.notice = about(
                        &app,
                        format_args!("was updated, and its view does not start: {error:#}"),
                    )
                }
            }
        }
        // A plugin asked for its own app's view, for a decision: the view
        // comes to the front and is told which request; psicl's frame
        // says who asked. Input goes to that view: the decision is its
        // app's to explain and to take.
        // WHAT IS QUEUED NOW IS TAKEN, AND NO MORE: one that is queued
        // while these are shown stays queued for this terminal's next
        // turn, which comes at once ([`App::presentation_queued`]). So
        // for one queued after a view here was told to present, and so
        // for one queued while a view is brought to the front: the
        // settle made there takes none (`taking`). (Taken until none is
        // queued, a view that has its plugin present a new request each
        // time it is told to present keeps this turn from ending: no key
        // is taken meanwhile, and no other terminal of the process has a
        // turn.)
        let meanwhile = std::mem::replace(&mut self.taking, true);
        let queued = match meanwhile {
            true => Default::default(),
            false => driver.take_presentations(self.seat),
        };
        for presentation in queued {
            let already = self.presenting.as_ref().map_or(false, |(p, _)| {
                p.app == presentation.app && p.request == presentation.request
            });
            if already {
                continue;
            }
            // IT ENDED AFTER THIS TURN TOOK IT (decided, or ended with
            // nothing decided, in a burst the turn carried): it is passed
            // over, and that end is acted on with this. A request that
            // is over is not shown. (So too one the terminal showed
            // when this turn took it once more, whose view it gave up
            // for another on the way here: that end was left on the
            // list for this, [`App::leave_presentation`].)
            let terminal = driver.terminal(self.seat);
            if terminal.take_end(&presentation.app, &presentation.request) {
                continue;
            }
            if self
                .left
                .contains(&(presentation.app.clone(), presentation.request.clone()))
            {
                // The user walked away from this one: it waits in its app.
                self.undecided(driver, &presentation.app, &presentation.request);
                continue;
            }
            // One at a time: an earlier one that was not decided is over.
            self.leave_presentation(driver);
            let back = self.front.clone();
            match self.open_as(driver, &presentation.app, true) {
                Ok(()) => {
                    let body =
                        psio::to_pssz(&(presentation.route.clone(), presentation.request.clone()));
                    driver.tell_view(self.seat, &presentation.app, "present", body);
                    self.presenting = Some((presentation, back));
                    // (The person was taken to another view: the key the
                    // view behind was given has had its time.)
                    self.keyed = None;
                    self.carry(driver);
                }
                Err(error) => {
                    crate::dev_log(&format!(
                        "{} could not be presented: {error:#}",
                        presentation.app
                    ));
                    self.front = back;
                    self.undecided(driver, &presentation.app, &presentation.request);
                }
            }
        }
        self.taking = meanwhile;
        // The decision is made, or the request ended with nothing decided
        // (at another terminal too: it is over for every one): back to
        // where the user was. It is not among those this user left.
        // (NOT IN A SETTLE MADE INSIDE THE TURN: an end that waits then
        // may be of a request the turn took and has not come to, and
        // the turn needs that end where it comes to the request, to
        // pass over it: read here, it would be gone. Every other end
        // is read at the turn's end, or taken before by a `present`
        // of its request anew.)
        let ended = match meanwhile {
            true => Default::default(),
            false => std::mem::take(&mut driver.terminal(self.seat).dismissed),
        };
        for done in ended {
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
                // The app psicl was started for, or the landing page: out.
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
    ///
    /// A REQUEST THAT IS OVER IS LEFT AS OVER, WHOEVER COMES TO IT
    /// FIRST. Where an end of the request that is shown waits for this
    /// terminal (its decision is made, or it ended with nothing
    /// decided: at another terminal, or by a `present` of it that was
    /// refused), the view is given up for where the person was, and
    /// that is all:
    ///   - IT IS NOT AMONG THOSE THIS PERSON LEFT: they decided it, or
    ///     touched nothing. Presented anew, it is shown as any other.
    ///   - IT IS NOT ENDED ONCE MORE: its record is gone, and a request
    ///     of that name that is open now is another one, presented
    ///     since (for another terminal, it may be). The one door would
    ///     end that.
    ///   - THE END THAT WAITED IS LOOKED AT, AND STAYS ON THE TERMINAL'S
    ///     LIST. There is one end of a request however often the
    ///     terminal holds it, and the turn that runs may have the same
    ///     request before it once more (presented again while it was
    ///     shown): the turn passes over that one by this end. (Taken
    ///     here, nothing told the turn that the one it took is over:
    ///     it was shown, and the request that had just taken its place
    ///     was ended undecided for it.) The end is taken where the
    ///     terminal reads its list next: at the end of the turn that
    ///     runs, or in the settle the home key ends with. A terminal
    ///     that leaves takes its list with it.
    /// So on every road here: another presentation that takes its place
    /// in a turn, the home key, the terminal's leaving; and the view
    /// that says it is done, which this terminal comes to only after it
    /// read the ends.
    fn leave_presentation(&mut self, driver: &mut Driver) {
        if let Some((presentation, back)) = self.presenting.take() {
            self.front = back;
            let terminal = driver.term(self.seat);
            if terminal.end_waits(&presentation.app, &presentation.request) {
                return;
            }
            // (Remembered as left, the newest last; the oldest is
            // forgotten where that makes one more than the most.)
            self.left
                .push_back((presentation.app.clone(), presentation.request.clone()));
            while self.left.len() > LEFT_MOST {
                self.left.pop_front();
            }
            self.undecided(driver, &presentation.app, &presentation.request);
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
    /// screen, in psicl's own colour; the user says when to go on.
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

    /// A PRESENTATION IS QUEUED FOR THIS TERMINAL, WHOEVER QUEUED IT:
    /// the terminal's next turn takes it ([`App::settle`] takes what is
    /// queued when it comes to them, and no more). BOTH LOOPS THAT STEP
    /// FOR A TERMINAL ASK THIS beside the terminal's mark
    /// ([`App::carried`]), and give the driver's next step no time to
    /// wait where it is so: the terminal's own ([`App::step`]) and the
    /// broker process's, for each terminal attached (`crate::brokerd`).
    /// The turn then comes as soon as the step is over, and what is
    /// already there for the loop (a key) is taken between two such
    /// turns as between any two. WHAT THIS HOLDS THAT THE MARK DOES
    /// NOT: a presentation queued by a burst that no turn of a terminal
    /// carried. The driver's step queues one in the burst it begins
    /// with; where that burst ends at its most with work left, the step
    /// gives the thread up once, and its loop may take something else
    /// that is ready then and make a pass in which no terminal has a
    /// turn. No mark is set by that, and the step after it finds
    /// nothing to carry. The driver is told nothing of this, and keeps
    /// nothing.
    pub fn presentation_queued(&self, driver: &Driver) -> bool {
        !driver.term(self.seat).presentations.is_empty()
    }

    /// One step of a session that has the driver to itself.
    pub async fn step(&mut self, driver: &mut Driver, limit: Duration) -> bool {
        // (What a transaction found when it reached the key, in the step
        // before this one.)
        if self.session_notice(driver) {
            return true;
        }
        // (As long as the caller says: the driver's step ends by itself
        // when a time somebody set is reached, with a question open too.
        // And for no time on either of two words of this terminal's.
        // A PRESENTATION IS QUEUED FOR IT, whoever queued it
        // ([`App::presentation_queued`]): the turn below takes it,
        // which is something that happened whatever the driver's step
        // says. A BURST IT CARRIED SINCE ITS LAST TURN BEGAN CARRIED
        // SOMETHING ([`App::carried`]): the turn below acts on what
        // that brought. The mark is read and not taken: it stands until
        // that turn begins, also where this step is given up while it
        // waits.)
        let due = self.presentation_queued(driver) || self.carried();
        let wait = if due { Duration::ZERO } else { limit };
        let handled = driver.step(wait).await;
        self.after(driver).await || handled || due
    }

    /// What this terminal does after the driver stepped (a broker process
    /// steps its one driver once and then lets each terminal act): it
    /// acts on what came up for it, and its sign-in screen goes on.
    /// THIS IS THE TERMINAL'S TURN: whether a burst it carries here
    /// carried anything is said anew ([`App::carried`]).
    pub async fn after(&mut self, driver: &mut Driver) -> bool {
        self.carried = false;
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
    /// psicl's own (F1: the home screen); otherwise to the view in front.
    pub fn key(&mut self, driver: &mut Driver, key: Key) {
        // (Until this key is handed to a view, the person's last key went to none.)
        self.keyed = None;
        // (The bar's mark of a transaction that was sent stands until the person's next key: this one.)
        self.sent = false;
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
            // The client's own keys: F1 and Ctrl-G. Never sent to a view.
            let home_key = key.code == "F1" || (key.ctrl && key.code.eq_ignore_ascii_case("g"));
            // The home key leads away from the client's own sign-in screen,
            // as a press on the bar's `psicl` does: the screen is left, and
            // the person is where they were.
            if home_key && self.signin.take().is_some() {
                self.signin_wake(driver);
                return;
            }
            // The client's own sign-in screen takes every other key while shown.
            if let Some(signin) = self.signin.as_mut() {
                if let crate::signin::Step::Leave = signin.key(&key, driver.vault()) {
                    self.signin = None;
                }
                // (A key may have begun the wait for the browser, or ended it.)
                self.signin_wake(driver);
                return;
            }
            if home_key && self.presenting.is_some() {
                // Out of the presented view, undecided; AND WHAT THE SAME
                // APP HAS QUEUED FOR THIS TERMINAL AT THIS MOMENT IS ENDED
                // UNDECIDED WITH IT. (One that stays queued comes up in
                // this key's own turn, below: from a view that has its
                // plugin present a new request each time it is told to
                // present, the key then leads into that view again.) It
                // is ended as the one that is shown is: the caller that
                // needed the decision has the plugin's refusal as it was,
                // and the plugin is asked nothing more. What another app
                // has queued stays and comes up in its turn. What another
                // terminal has queued stays too, but for the requests
                // that end here: such a request is over for every
                // terminal ([`Driver::presentation_undecided`]). THE KEY
                // PUTS NOTHING IT ENDS WHILE IT IS QUEUED AMONG THOSE THE
                // USER LEFT: such a request is shown when its plugin
                // presents it again, unless it is among them from
                // before. The one that was shown is among them, as any
                // the user leaves, unless it was over when the key came
                // ([`App::leave_presentation`]). (A queued one that
                // this terminal held has its end on the terminal's
                // list, as any request it holds has:
                // [`Driver::presentation_over`].) And
                // an app whose plugin presents a NEW request each time
                // one of its requests is ended undecided comes up again
                // after the key. (The one the user left, presented again
                // under the same name, is ended again and is not shown.)
                let app = self.presenting.as_ref().map(|(shown, _)| &shown.app);
                let app = app.cloned().unwrap_or_default();
                self.leave_presentation(driver);
                for queued in std::mem::take(&mut driver.terminal(self.seat).presentations) {
                    if queued.app == app {
                        driver.presentation_undecided(&queued.app, &queued.request);
                    } else {
                        driver.terminal(self.seat).presentations.push_back(queued);
                    }
                }
                self.settle(driver);
                return;
            }
            // What psicl tells of a transaction sent in the background is
            // on the bars: the key lets that one go, and does nothing else.
            if home_key && self.told_shown().is_some() {
                self.told.pop_front();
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
                    // nothing with it twice in a row is left by the client.
                    // The client's own key is sent to no view; where a
                    // view is in front for a decision it ends, undecided,
                    // what that app has shown and queued for this terminal
                    // at that moment (above). An app whose plugin presents
                    // a NEW request each time one of its requests is ended
                    // undecided comes up again after that key; the one
                    // the user left so, presented again under the same
                    // name, is ended again and is not shown.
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

    /// The home screen's keys: an app by its row or its number; `u`: the
    /// next account of the vault; `o`: sign out; `s`: the client's sign-in
    /// screen (signing in, or as another account); `q`: leave.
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
            ("o", _) if !driver.user.is_empty() => {
                driver.terminal(self.seat).switch = Some(None);
                driver.terminal(self.seat).quit = true;
            }
            // (The person's own key on the client's own list, as a press on
            // the bar's account is: no view asked.)
            ("s", _) => {
                let signin = self.sign_in_screen(driver, driver.accounts(), "");
                self.signin = Some(signin);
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
            self.notice = not_opened(&service, &error);
            self.front = None;
        }
    }

    pub fn mouse(&mut self, driver: &mut Driver, kind: &str, x: u16, y: u16) {
        if self.moved.is_some() {
            return;
        }
        // (A press is the person's act as a key is: their last key is the last no more, and the
        // bar's mark of a transaction that was sent comes down. A press on a region a view
        // declared is handed on as that key, below.)
        if kind == "down" {
            self.keyed = None;
            self.sent = false;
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

    /// A press on the bar: `psicl` is the home key; the account opens the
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
            if self.signin.take().is_none() && !self.direct {
                self.toggle_home(driver);
            }
            self.signin_wake(driver);
        } else if account.contains(&x) && self.signin.is_none() {
            // (The person's own act, on the client's own bar: no view asked,
            // and no rule of a view's is in the way.)
            let signin = self.sign_in_screen(driver, driver.accounts(), "");
            self.signin = Some(signin);
        }
    }

    /// What psicl tells of a transaction sent in the background that IS ON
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

    /// What the bar calls what is in front: an app by the name the list
    /// reads it by.
    fn bar_name(&self) -> String {
        match (&self.signin, &self.front) {
            (Some(_), _) => "sign in".to_string(),
            (None, Some(service)) => psibase_client_plugin::apps::name_of(service).to_string(),
            (None, None) => "home".to_string(),
        }
    }

    /// The home screen, as a frame: psicl draws it as a view draws its own.
    /// `accounts`: those the vault has a key for.
    fn home(&self, driver: &Driver, accounts: &[String]) -> term::Frame {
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
        // (The names' column: two cells wider than the longest name of the
        // list, and 14 at least. What is said of an open app stands after
        // it, in one column in every row.)
        use psibase_client_plugin::apps::name_of;
        let names = self
            .available
            .iter()
            .map(|service| name_of(service).chars().count())
            .max()
            .map_or(14, |longest| (longest + 2).max(14));
        if self.available.is_empty() {
            line(
                HOME_FIRST_ROW,
                "No app with a terminal view was found. (`psicl apps` says what there is.)"
                    .to_string(),
                9,
                0,
            );
        }
        for (i, service) in self.available.iter().enumerate().skip(offset).take(height) {
            let open = self.open.iter().any(|o| o == service);
            let mark = if i == self.home_selected { "▸" } else { " " };
            // (By the name a person reads, where the app has one: the one list, psibase_client_plugin::apps.)
            let name = name_of(service);
            let text = format!(
                "{mark} {:>digits$}  {name:<names$}{}",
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
        let who = if driver.user.is_empty() {
            "nobody is signed in".to_string()
        } else {
            format!("signed in as {}", driver.user)
        };
        line(below, format!("Accounts: {who}"), 15, term::style::BOLD);
        let others: Vec<&String> = accounts.iter().filter(|a| **a != driver.user).collect();
        let text = match others.len() {
            0 => "No other account's key is in the vault (`psicl key import`).".to_string(),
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
                    format!("psicl: {what}."),
                    String::new(),
                    format!("Press Enter to continue {how}."),
                    "What was open here (a question, a half-typed command) is discarded: it was for the session that is over.".to_string(),
                ],
            );
        }
        // The way out is always said, and is always the client's.
        let leave = if self.presenting.is_some() {
            "F1 back, undecided".to_string()
        } else if self.signin.is_some() {
            "Esc back  Ctrl-C leaves".to_string()
        } else if self.direct {
            "Ctrl-C leaves".to_string()
        } else if self.at_home() {
            match &self.back {
                Some(back) => format!(
                    "F1 back to {}  Ctrl-C leaves",
                    psibase_client_plugin::apps::name_of(back)
                ),
                None => "Ctrl-C leaves".to_string(),
            }
        } else {
            "Esc back  F1 or ^G home  Ctrl-C leaves".to_string()
        };
        let (home, keys);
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
            (Some(signin), _) => {
                let (_, _, cols, rows) = screen::view_region(self.size.0, self.size.1);
                home = signin.frame(cols, rows);
                ("sign in", Some(&home), signin.hint())
            }
            (None, front) => match front {
                Some(service) => (
                    psibase_client_plugin::apps::name_of(service),
                    driver.term(self.seat).frames.get(service),
                    driver
                        .term(self.seat)
                        .hints
                        .get(service)
                        .map(String::as_str)
                        .unwrap_or(""),
                ),
                None => {
                    let accounts = driver.accounts();
                    home = self.home(driver, &accounts);
                    keys = home_hint(
                        screen::hint_room(self.size.0, &leave),
                        !driver.user.is_empty(),
                        next_account(&accounts, &driver.user).is_some(),
                    );
                    ("home", Some(&home), keys.as_str())
                }
            },
        };
        // A second psicl of this user: it has a broker and plugin instances
        // of its own, so what it shows is its own reading. Said where no
        // view can draw.
        let who = match driver.second_view {
            true => format!("{} (second view: separate from the first)", driver.user),
            false => driver.user.clone(),
        };
        // What the bar says of the connection: the socket's word, and of
        // THE APP IN FRONT that what it shows is not live while a
        // subscription of its is held (the driver's `said_to`). An app
        // behind says nothing.
        let connection = match &self.front {
            Some(front) => driver.said_to(front),
            None => driver.connection.clone(),
        };
        let chrome = Chrome {
            app: name,
            user: &who,
            network: &self.network,
            connection: &connection,
            block: driver.head.map(|h| h.block),
            hint,
            notice: &self.notice,
            told: self.told_shown().map(|told| (told, self.told.len() - 1)),
            sent: self.sent,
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

/// What the client says about an app: the app by the name the list reads
/// it by, then `what`.
fn about(app: &str, what: impl std::fmt::Display) -> String {
    format!("{} {what}", psibase_client_plugin::apps::name_of(app))
}

/// That an app could not be opened, and why.
fn not_opened(app: &str, error: &anyhow::Error) -> String {
    about(app, format_args!("could not be opened: {error:#}"))
}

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

/// The words of the home screen's keys, the widest row first: the list's
/// own, `u`, `s` where somebody is signed in, `s` where nobody is, `o`.
/// From row to row words are dropped from the right of a key's own, down
/// to its letter; `q quit` stands in every row.
const HOME_KEYS: [[&str; 5]; 7] = [
    [
        "↑↓ Enter, or a number: open an app",
        "u switch account",
        "s another account",
        "s sign in",
        "o sign out",
    ],
    [
        "↑↓ Enter or a number: open",
        "u switch",
        "s another account",
        "s sign in",
        "o sign out",
    ],
    [
        "↑↓ Enter or a number: open",
        "u switch",
        "s account",
        "s sign in",
        "o sign out",
    ],
    [
        "↑↓ Enter: open",
        "u switch",
        "s account",
        "s sign in",
        "o sign out",
    ],
    ["↑↓ Enter: open", "u", "s", "s sign in", "o sign out"],
    ["↑↓ Enter: open", "u", "s", "s", "o"],
    ["↑↓ Enter", "u", "s", "s", "o"],
];

/// THE HOME SCREEN'S KEYS FOR THE CLIENT'S BAR, in as many words as `room`
/// cells hold ([`HOME_KEYS`]: the first row that fits, so that the bar cuts
/// nothing off). It names every key that acts now and no other: `s`
/// always (the client's sign-in screen); `u` where the vault has an account
/// to switch to (`switches`); `o` where somebody is signed in.
fn home_hint(room: usize, signed_in: bool, switches: bool) -> String {
    let worded = |[list, u, another, sign_in, o]: &[&str; 5]| {
        let u = switches.then_some(*u);
        let keys = match signed_in {
            true => [Some(*list), u, Some(*another), Some(*o)],
            false => [Some(*list), Some(*sign_in), u, None],
        };
        let mut line = keys.into_iter().flatten().collect::<Vec<_>>().join("   ");
        line.push_str("   q quit");
        line
    };
    HOME_KEYS
        .iter()
        .map(worded)
        .find(|line| line.chars().count() <= room)
        .unwrap_or_else(|| worded(&HOME_KEYS[HOME_KEYS.len() - 1]))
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
        bail!("this is not a terminal: for scripts there are `psicl call` and `psicl open --headless`");
    }
    Ok(size)
}

/// psicl, full screen, until the user leaves it (or asks to be somebody else).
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

    attended(&mut app, &mut rx, &mut out).await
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
                let Some(event) = event else { return Ok(app.leave()) };
                if terminal_event(app, event) {
                    return Ok(app.leave());
                }
                while let Ok(event) = events.try_recv() {
                    if terminal_event(app, event) {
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
            // psicl's own keys: no view sees them.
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
/// F1                               psicl's own: the home screen (the apps)
/// text:alice                       the characters, one key each
/// wait:500                         let 500 ms pass
/// until:105.0000                   wait until the screen shows this text (at most 30 s)
/// gone:Sending                     wait until the screen no longer shows it
/// dump                             write the screen now
/// colours                          write where psicl's reserved colour is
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
    Ok(match ended {
        Some(outcome) => outcome,
        None => app.leave(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::tests::{
        a_driver, another_process_writes_the_session, answer_of, asks_host, the_view_asks,
    };
    use crate::views::tests::Fake;
    use psibase_client_plugin::host;

    /// The terminal 1 of a test, at "psibase.test". No list of apps was
    /// made for it: the trial of its key is due, as it always was.
    fn a_terminal(driver: &mut Driver, named: bool, size: (u16, u16)) -> App {
        let due = KeyTrial::Due;
        App::new(driver, 1, named, Vec::new(), due, "psibase.test", size)
    }

    /// A session in this process on `driver`, the same, at its home screen.
    fn a_seat(driver: Driver) -> Seat {
        let due = KeyTrial::Due;
        Seat::local(driver, None, Vec::new(), due, "psibase.test", (100, 30)).unwrap()
    }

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

    /// WITH NO TERMINAL VIEW OF THE LANDING PAGE'S APP, THE TERMINAL'S HOME
    /// IS PSICL'S OWN LIST. The apps found with a terminal view are `shop`
    /// and an app called `www` (the name the landing page's app had
    /// before); the landing page's app, `home`, is not among them. No app
    /// is the terminal's home: psicl's own list is in front, and both are
    /// in it as apps among the others (compared as a set: the list's
    /// order is another matter). THE FAULT: the name `www` taken for the
    /// landing page's app: it is the terminal's home, and not in the list.
    #[test]
    fn with_no_view_of_the_landing_pages_app_the_terminals_home_is_psicls_own_list() {
        let (mut driver, _plugin, _home) = a_driver("tui-own-list", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let found = vec!["www".to_string(), "shop".to_string()];
        let due = KeyTrial::Due;
        let app = App::new(&mut driver, 1, false, found, due, "psibase.test", (100, 20));
        let shown = app.grid(&driver).to_text();
        let mut listed = app.available.clone();
        listed.sort();
        assert_eq!(
            (
                app.home.clone(),
                listed,
                app.front.clone(),
                shown.contains("Your apps")
            ),
            (
                None,
                vec!["shop".to_string(), "www".to_string()],
                None,
                true
            )
        );
    }

    /// THE HOME SCREEN'S LIST ENDED IN THE SIGN-IN: the person reads on the
    /// frame that not every app is listed, and why, in the sentence the
    /// list ended with. A list that reached its last candidate says
    /// nothing. THE FAULT: a list that is short with no word of it.
    #[test]
    fn a_list_of_apps_that_ended_in_the_sign_in_says_so_on_the_frame() {
        let (mut driver, _plugin, _home) = a_driver("tui-list-ended", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = a_terminal(&mut driver, false, (160, 20));
        app.first(&mut driver, None).unwrap();
        let says =
            |app: &App, driver: &Driver, words: &str| app.grid(driver).to_text().contains(words);
        app.list_ended(None);
        let whole = says(&app, &driver, "not every app is listed");
        app.list_ended(Some("the network no longer takes this sign-in".to_string()));
        let ended = "not every app is listed: the network no longer takes this sign-in";
        assert_eq!((whole, says(&app, &driver, ended)), (false, true));
    }

    /// What psicl tells of a transaction an app sent in the background is
    /// on this terminal's bars, the oldest first, until THE PERSON lets it
    /// go with the client's own key or a press on the title bar. Nothing an
    /// app does lets it go.
    #[test]
    fn what_an_app_sent_in_the_background_stays_on_the_bars_until_the_person_lets_it_go() {
        use crate::background::{Acted, Told};
        let (mut driver, _plugin, _home) = a_driver("tui-told", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        // (Not opened for one app by name: the home key leads home here.)
        let mut app = a_terminal(&mut driver, false, (100, 20));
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
                    " psicl  ⚠ exchange1 sent a background transaction. It was applied."
                ) && title.ends_with(" F1: seen (2 more)"),
                "{title}"
            );
            assert_eq!(status, " ⚠ exchange1 says: cancel order 7 at its time");
            assert!(reserved, "both bars are in psicl's colour");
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
                " psicl  ⚠ exchange1 sent a background transaction. It was not applied."
            ) && title.ends_with(" F1: seen (1 more)"),
            "{title}"
        );
        assert_eq!(status, " ⚠ exchange1 says: cancel order 8 at its time");
        assert!(reserved);
        assert_eq!(app.front.as_deref(), Some("shop"));
        // A press on the title bar does the same (on its `psicl` too, which is the way home otherwise).
        app.mouse(&mut driver, "down", 2, 0);
        let (title, status, reserved) = bars(&app, &driver);
        assert!(
            title.starts_with(
                " psicl  ⚠ exchange1 sent a background transaction. No answer: it may still be applied."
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
        let mut app = a_terminal(&mut driver, false, (100, 20));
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

    /// Terminal 1 with shop's view in front, and its bar as it is with
    /// nothing sent. (With them, what the driver stands on: its home and
    /// shop's plugin.)
    fn at_shop(name: &str) -> (Driver, impl Sized, App) {
        let (mut driver, plugin, home) = a_driver(name, true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = a_terminal(&mut driver, false, (100, 20));
        driver.open_view(1, "shop", Box::new(Fake::default()));
        app.open.push("shop".to_string());
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        assert_eq!(bar(&app, &driver), SHOP);
        (driver, (home, plugin), app)
    }

    /// A transaction signed for terminal 1 was sent, as the driver leaves
    /// it at the end of its push (`Driver::push_ended`), and the terminal
    /// has its next turn.
    fn one_was_sent(app: &mut App, driver: &mut Driver) {
        driver.terminal(1).sent = true;
        app.settle(driver);
    }

    /// The bar with the mark of a transaction that was sent.
    const SHOP_SENT: &str = "psicl  shop ↑ alice";

    /// THE MARK OF A TRANSACTION THAT WAS SENT STAYS ON THE BAR UNTIL THE
    /// PERSON DOES SOMETHING, however many turns the terminal has
    /// meanwhile: the screen takes it from the driver once and keeps it,
    /// and nothing counts the turns. A later send leaves it as it is.
    /// THE FAULT: a mark that goes by itself after so many turns (a timer).
    #[test]
    fn the_mark_of_a_sent_transaction_stays_through_any_number_of_turns() {
        let (mut driver, _home, mut app) = at_shop("tui-sent-stays");
        one_was_sent(&mut app, &mut driver);
        assert_eq!(
            (bar(&app, &driver), driver.term(1).sent),
            (SHOP_SENT.to_string(), false),
            "the screen has taken it"
        );
        for _ in 0..1000 {
            app.settle(&mut driver);
        }
        assert_eq!(bar(&app, &driver), SHOP_SENT);
        // (Another is sent while it shows: the same one cell.)
        one_was_sent(&mut app, &mut driver);
        assert_eq!(bar(&app, &driver), SHOP_SENT);
    }

    /// THE PERSON'S NEXT KEY TAKES THE MARK DOWN, AND SO DOES THEIR NEXT
    /// PRESS: whichever key it is and wherever the press is. THE FAULT:
    /// nothing takes it down.
    #[test]
    fn a_key_or_a_press_takes_the_mark_of_a_sent_transaction_down() {
        let (mut driver, _home, mut app) = at_shop("tui-sent-down");
        one_was_sent(&mut app, &mut driver);
        let before_the_key = bar(&app, &driver);
        press(&mut app, &mut driver, &["x"]);
        let after_the_key = bar(&app, &driver);
        one_was_sent(&mut app, &mut driver);
        let before_the_press = bar(&app, &driver);
        // (In the view's region: no region of the bar's own.)
        app.mouse(&mut driver, "down", 40, 5);
        let after_the_press = bar(&app, &driver);
        assert_eq!(
            (
                before_the_key.as_str(),
                after_the_key.as_str(),
                before_the_press.as_str(),
                after_the_press.as_str()
            ),
            (SHOP_SENT, SHOP, SHOP_SENT, SHOP)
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
        let mut app = a_terminal(&mut driver, false, (100, 30));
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

    /// A BROKER PROCESS LEARNS FROM A TERMINAL'S OWN SIGN-IN SCREEN WHICH
    /// KEY THAT TERMINAL IS TO KEEP THE PASSPHRASE IT LENT FOR (a locked
    /// vault took the key in under it), and learns it ONCE: its loop
    /// sends the terminal one `keep` for it.
    ///
    /// FAULTS CAUGHT: what the screen has to tell not passed on (the
    /// terminal is never told, and the key is on file under a passphrase
    /// nobody keeps); the same key told again at the next turn.
    #[test]
    fn a_terminals_sign_in_screen_says_once_which_key_the_terminal_keeps_what_it_lent_for() {
        use crate::signin::SignIn;
        let (mut driver, _plugin, _home) = a_driver("tui-keeps", true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let mut app = a_terminal(&mut driver, false, (100, 30));
        app.signin = Some(SignIn::with_a_key_to_keep_for_a_test("alice"));
        assert_eq!(
            app.keeps_key().as_deref(),
            Some("alice"),
            "the screen has a key to tell its terminal, and the terminal's loop is given none"
        );
        assert_eq!(app.keeps_key(), None, "the same key is told again");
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
        let mut seat = a_seat(driver);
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
        let mut app = a_terminal(&mut driver, false, (100, 30));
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
        let signed_out = "psicl: this home is now signed out (changed in another terminal).";
        let terminal = |name: &str| {
            let (mut driver, _plugin, home) = a_driver(name, false);
            another_process_writes_the_session(&home, Some("alice"));
            driver.attend();
            let seat = a_seat(driver);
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

    /// A plugin's request for the user's files brings up psicl's OWN
    /// chooser on the terminal whose view asked: in the view's region,
    /// under a bar in psicl's colour that names the app; every key goes
    /// to it and none to the view; what is taken there is the answer.
    #[test]
    fn the_chooser_of_files_is_psicls_own_screen_and_takes_every_key_until_it_is_answered() {
        let (mut driver, plugin, home) = a_driver("tui-chooser", true);
        let dir = std::fs::canonicalize(&home.0).unwrap().join("device");
        std::fs::create_dir_all(dir.join("site")).unwrap();
        std::fs::write(dir.join("a.txt"), b"abc").unwrap();
        std::fs::write(dir.join("b.txt"), b"defg").unwrap();
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        // (The directory the terminal was started in: where its chooser opens.)
        driver.terminal(1).cwd = Some(dir.clone());
        let mut app = a_terminal(&mut driver, true, (100, 20));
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
        // The bar is psicl's, in the colour no view can use, and names the app that asked.
        let last = text.lines().last().unwrap();
        assert!(
            last.contains("⚠ psicl, for the app shop:") && last.contains("Space mark"),
            "{last}"
        );
        assert!(crate::screen::is_reserved(grid.at(3, 19).bg));
        // No box of a question is drawn over it.
        assert!(!text.contains("psicl asks, for the app"));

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

    /// alice at a terminal with the views of `shop` and `bank` open, `shop`
    /// in front, and no landing page (home is psicl's own list). With the
    /// driver: `shop`'s plugin, the home, the screen, and the two views.
    fn at_two_views(name: &str) -> (Driver, Fake, crate::driver::tests::OwnHome, App, Fake, Fake) {
        let (mut driver, plugin, home) = a_driver(name, true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let (shop, bank) = (Fake::default(), Fake::default());
        driver.open_view(1, "shop", Box::new(shop.clone()));
        driver.open_view(1, "bank", Box::new(bank.clone()));
        let listed = vec!["shop".to_string(), "bank".to_string()];
        let mut app = App::new(
            &mut driver,
            1,
            false,
            listed.clone(),
            KeyTrial::Due,
            "psibase.test",
            (100, 24),
        );
        app.open = listed;
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        (driver, plugin, home, app, shop, bank)
    }

    /// The view will ask for the client's sign-in screen when it is next told anything.
    fn will_ask_to_sign_in(view: &Fake) {
        use psibase_client_plugin::envelope::HOST;
        let asked = term::screen::api::args::sign_in {
            then: String::new(),
        };
        view.will_send(HOST, 0, "sign_in", &psio::to_pssz(&asked));
    }

    /// The view will ask for `app` to be opened when it is next told anything.
    fn will_ask_to_open(view: &Fake, app: &str) {
        use psibase_client_plugin::envelope::HOST;
        let asked = term::screen::api::args::open {
            app: app.to_string(),
        };
        view.will_send(HOST, 0, "open", &psio::to_pssz(&asked));
    }

    /// The view is told something that is NO KEY OF THE PERSON'S, as a tick
    /// is: what it was to ask, it asks of itself.
    fn poked(app: &mut App, driver: &mut Driver, view: &str) {
        driver.tell_view(1, view, "poke", vec![]);
        app.settle(driver);
    }

    /// What the client's bar says is in front, and for whom.
    fn bar(app: &App, driver: &Driver) -> String {
        let text = app.grid(driver).to_text();
        let first = text.lines().next().unwrap_or_default().trim();
        first.trim_end_matches(" @ psibase.test").to_string()
    }

    /// A press on the client's bar: on its `psicl` (the home key, by the
    /// pointer), or on the account.
    fn bar_pressed(app: &mut App, driver: &mut Driver, on_the_account: bool) {
        let name = app.bar_name();
        let (home, _, account) = screen::bar_regions(&name, "alice", "psibase.test");
        let x = if on_the_account {
            account.start
        } else {
            home.start
        };
        app.mouse(driver, "down", x, 0);
    }

    const SHOP: &str = "psicl  shop │ alice";
    const BANK: &str = "psicl  bank │ alice";
    const SIGN_IN: &str = "psicl  sign in │ alice";

    /// THE CLIENT'S SIGN-IN SCREEN COMES UP FOR A VIEW ONLY WHEN THAT VIEW IS
    /// IN FRONT AND THE PERSON'S LAST KEY WENT TO IT (gofractally/psibase#3106).
    /// What a view behind asks, and what the view in front asks of itself (at
    /// its start, at a tick, in a loop), is dropped and not kept. The
    /// client's own press on the bar's account is under no such rule.
    #[test]
    fn a_view_behind_or_one_given_no_key_does_not_bring_the_sign_in_screen_up() {
        let (mut driver, _plugin, _home, mut app, shop, bank) = at_two_views("tui-sign-in-heard");

        // WITH NO KEY, at its start: the view in front asks of itself. Nothing comes up.
        will_ask_to_sign_in(&shop);
        poked(&mut app, &mut driver, "shop");
        assert_eq!(bar(&app, &driver), SHOP);

        // NOT IN FRONT: a view behind asks while the person's key goes to the one in front.
        // Nothing comes up, and nothing is kept for when that view is in front and is given a key.
        will_ask_to_sign_in(&bank);
        driver.tell_view(1, "bank", "poke", vec![]);
        press(&mut app, &mut driver, &["x"]);
        let behind = bar(&app, &driver);
        app.open(&mut driver, "bank").unwrap();
        press(&mut app, &mut driver, &["x"]);
        assert_eq!((behind.as_str(), bar(&app, &driver).as_str()), (SHOP, BANK));

        // OF ITSELF: the key a view was given counts no more once the person did anything else.
        // They went home and back with the home key, and then by a press on the bar: what the
        // view asks after either brings nothing up.
        press(&mut app, &mut driver, &["F1", "F1"]);
        will_ask_to_sign_in(&bank);
        poked(&mut app, &mut driver, "bank");
        let after_the_home_key = bar(&app, &driver);
        press(&mut app, &mut driver, &["x"]);
        bar_pressed(&mut app, &mut driver, false);
        bar_pressed(&mut app, &mut driver, false);
        will_ask_to_sign_in(&bank);
        poked(&mut app, &mut driver, "bank");
        assert_eq!(
            (after_the_home_key.as_str(), bar(&app, &driver).as_str()),
            (BANK, BANK)
        );

        // THE CLIENT'S OWN PRESS on the bar's account brings the screen up, where the view's
        // ask with no key was just dropped: no view asked, and no rule of a view's is in the way.
        bar_pressed(&mut app, &mut driver, true);
        assert_eq!(bar(&app, &driver), SIGN_IN);
    }

    /// ASKED FOR AGAIN AND AGAIN BY A VIEW THAT HAS A KEY OF THE PERSON'S, THE
    /// SIGN-IN SCREEN IS ONE SCREEN (gofractally/psibase#3106): what the
    /// person typed on it stays, the view sees none of its keys, and the home
    /// key leads away from it for good. A sign-in screen the client brought
    /// up itself is not replaced by a view's.
    #[test]
    fn the_sign_in_screen_is_one_screen_however_often_a_view_asks_and_the_home_key_leads_away() {
        let (mut driver, _plugin, _home, mut app, shop, bank) = at_two_views("tui-sign-in-one");
        app.open(&mut driver, "bank").unwrap();

        // AFTER A KEY THE PERSON GAVE IT the view's ask is heard, also when it comes at a tick
        // after that key. (A view behind asks after it in the same turn: the one in front is
        // the one heard.)
        let heard = bank.got().len();
        press(&mut app, &mut driver, &["x"]);
        will_ask_to_sign_in(&bank);
        will_ask_to_sign_in(&shop);
        driver.tell_view(1, "bank", "poke", vec![]);
        driver.tell_view(1, "shop", "poke", vec![]);
        app.settle(&mut driver);
        assert_eq!(bar(&app, &driver), SIGN_IN);

        // ASKED FOR AGAIN while it is shown, it is the one screen: what the person typed on it
        // is still there.
        press(&mut app, &mut driver, &["Enter", "b", "o"]);
        will_ask_to_sign_in(&bank);
        poked(&mut app, &mut driver, "bank");
        let shown = app.grid(&driver).to_text();
        assert!(
            bar(&app, &driver) == SIGN_IN && shown.contains("Account  bo"),
            "{shown}"
        );

        // THE VIEW IS TOLD NOTHING OF IT: it heard the one key the person gave it and this
        // test's two pokes, and none of the keys typed on the screen.
        let told: Vec<String> = bank
            .got()
            .iter()
            .skip(heard)
            .map(|told| told.method.clone())
            .collect();
        assert_eq!(told, ["key", "poke", "poke"]);

        // THE HOME KEY LEADS AWAY FROM IT, to where the person was; and the view, which asks
        // on, does not bring it back.
        press(&mut app, &mut driver, &["F1"]);
        let left = bar(&app, &driver);
        will_ask_to_sign_in(&bank);
        poked(&mut app, &mut driver, "bank");
        assert_eq!((left.as_str(), bar(&app, &driver).as_str()), (BANK, BANK));

        // A SIGN-IN SCREEN THE CLIENT BROUGHT UP ITSELF (the account's key was replaced) is not
        // replaced by a view's: the person's last key went to the view, the client's screen came
        // of itself, and the view's ask changes nothing on it.
        press(&mut app, &mut driver, &["x"]);
        driver.terminal(1).key_replaced = true;
        app.settle(&mut driver);
        will_ask_to_sign_in(&bank);
        poked(&mut app, &mut driver, "bank");
        let shown = app.grid(&driver).to_text();
        assert!(shown.contains("alice's key was replaced, so"), "{shown}");
    }

    /// A SIGN-IN THE NETWORK NO LONGER TAKES LEADS TO THE SIGN-IN SCREEN.
    /// The driver said that the network no longer takes alice's sign-in
    /// and that it could not be renewed here (her key is locked:
    /// `driver/renewal.rs`). The terminal brings up the client's sign-in
    /// screen of itself, which says so in its own words, and the notice
    /// says the same. Nothing says that a key was replaced: none was. ONCE:
    /// the person leaves the screen, the next refused read makes the
    /// driver say the same again, and the screen does not come back over
    /// what the person went to. THE FAULT: nothing comes up; or the words
    /// of a replaced key; or a screen that comes back at every read.
    #[test]
    fn a_sign_in_the_network_no_longer_takes_brings_up_the_sign_in_screen_in_its_own_words() {
        let (mut driver, _plugin, _home, mut app, _shop, _bank) = at_two_views("tui-not-taken");
        driver.terminal(1).sign_in_not_taken = true;
        app.settle(&mut driver);
        let shown = app.grid(&driver).to_text();
        // (The bar names what is in front first; the notice follows on it.)
        let came_up = bar(&app, &driver).starts_with(SIGN_IN);
        let notice = app.notice.clone();
        press(&mut app, &mut driver, &["Esc"]);
        driver.terminal(1).sign_in_not_taken = true;
        app.settle(&mut driver);
        let came_back = bar(&app, &driver).starts_with(SIGN_IN);
        assert_eq!(
            (
                came_up,
                notice,
                shown.contains("The network no longer takes alice's sign-in on this terminal."),
                shown.contains("key was replaced"),
                came_back
            ),
            (
                true,
                "the network no longer takes alice's sign-in: sign in again".to_string(),
                true,
                false,
                false
            )
        );
    }

    /// A terminal `cols` wide at psicl's own list, of the apps `shop` and
    /// `bank`, with `user` signed in ("": nobody). `back`: the person came
    /// to the list from `shop` by the home key, so there is a way back.
    fn at_the_list(
        name: &str,
        user: &str,
        cols: u16,
        back: bool,
    ) -> (Driver, crate::driver::tests::OwnHome, App) {
        let dir =
            std::env::temp_dir().join(format!("psicl-driver-test-{}-{name}", std::process::id()));
        let (mut driver, _plugin, home) =
            crate::driver::tests::a_driver_at(dir, true, user, "shop");
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let listed = vec!["shop".to_string(), "bank".to_string()];
        let mut app = App::new(
            &mut driver,
            1,
            false,
            listed,
            KeyTrial::Due,
            "psibase.test",
            (cols, 24),
        );
        if back {
            driver.open_view(1, "shop", Box::new(Fake::default()));
            app.open = vec!["shop".to_string()];
            app.front = Some("shop".to_string());
            app.settle(&mut driver);
            press(&mut app, &mut driver, &["F1"]);
        }
        (driver, home, app)
    }

    /// The keys the client's bar names at the foot of the screen, beside
    /// its own corner (`leave`).
    fn keys_named(app: &App, driver: &Driver, leave: &str) -> String {
        let text = app.grid(driver).to_text();
        let foot = text.lines().last().unwrap_or_default().trim();
        foot.strip_suffix(leave).unwrap_or(foot).trim().to_string()
    }

    /// ON PSICL'S OWN LIST THE KEY `s` BRINGS UP THE CLIENT'S SIGN-IN SCREEN,
    /// where nobody is signed in and where somebody is; the screen's own
    /// first sentence says which. THE FAULT: the key not taken.
    #[test]
    fn on_psicls_own_list_the_key_s_brings_up_the_clients_sign_in_screen() {
        const NOBODY: &str = "Nobody is signed in at this terminal.";
        const ANOTHER: &str =
            "alice is signed in at this terminal; signing in as another account ends that session.";
        let pressed = |name: &str, user: &str| {
            let (mut driver, _home, mut app) = at_the_list(name, user, 100, false);
            let before = bar(&app, &driver);
            press(&mut app, &mut driver, &["s"]);
            let shown = app.grid(&driver).to_text();
            let says: Vec<&str> = [NOBODY, ANOTHER]
                .into_iter()
                .filter(|sentence| shown.contains(sentence))
                .collect();
            (before, bar(&app, &driver), says)
        };
        assert_eq!(
            (pressed("tui-s-nobody", ""), pressed("tui-s-alice", "alice")),
            (
                (
                    "psicl  home │ not signed in".to_string(),
                    "psicl  sign in │ not signed in".to_string(),
                    vec![NOBODY]
                ),
                (
                    "psicl  home │ alice".to_string(),
                    SIGN_IN.to_string(),
                    vec![ANOTHER]
                )
            )
        );
    }

    /// The states of the home screen's keys: whether somebody is signed in,
    /// whether the vault has an account to switch to, and the keys that act
    /// then, in the order the bar names them.
    const KEY_STATES: [(bool, bool, &str); 4] = [
        (true, true, "usoq"),
        (true, false, "soq"),
        (false, true, "suq"),
        (false, false, "sq"),
    ];

    /// THE HOME SCREEN'S KEYS ARE NEVER CUT, AND THE BAR NAMES EVERY KEY THAT
    /// ACTS AND NO OTHER. The rooms are those of a terminal of 80 and of
    /// 100 columns, each with no way back and with a way back to `shop`,
    /// and of 80 columns with a way back to an app of the longest name an
    /// account can have. In each room and each state the words fit, end
    /// with `q quit`, and name `s`, `u` where the vault has an account to
    /// switch to, and `o` where somebody is signed in. THE FAULTS: the
    /// widest wording in a narrower room; `o sign out` named where nobody
    /// is signed in.
    #[test]
    fn the_home_screens_keys_fit_every_room_and_name_each_key_that_acts_and_no_other() {
        let rooms = [
            screen::hint_room(80, "Ctrl-C leaves"),
            screen::hint_room(100, "Ctrl-C leaves"),
            screen::hint_room(80, "F1 back to shop  Ctrl-C leaves"),
            screen::hint_room(100, "F1 back to shop  Ctrl-C leaves"),
            screen::hint_room(80, "F1 back to abcdefghijklmnopqr  Ctrl-C leaves"),
        ];
        let mut faults = Vec::new();
        for (signed_in, switches, acting) in KEY_STATES {
            for room in rooms {
                let line = home_hint(room, signed_in, switches);
                // (The key each part begins with, after the list's own words.)
                let named: String = line
                    .split("   ")
                    .skip(1)
                    .filter_map(|part| part.chars().next())
                    .collect();
                let fits = line.chars().count() <= room;
                if !(fits && line.ends_with("   q quit") && named == acting) {
                    faults.push((signed_in, switches, room, line));
                }
            }
        }
        assert_eq!(faults, Vec::<(bool, bool, usize, String)>::new());
    }

    /// A ROOM OF 95 CELLS SHOWS EVERY WORD, in each state. THE FAULT: a
    /// narrower wording where the widest fits.
    #[test]
    fn a_room_of_95_cells_shows_every_word_of_the_home_screens_keys() {
        let whole: Vec<String> = KEY_STATES
            .iter()
            .map(|(signed_in, switches, _)| home_hint(95, *signed_in, *switches))
            .collect();
        assert_eq!(
            whole,
            [
                "↑↓ Enter, or a number: open an app   u switch account   s another account   o sign out   q quit",
                "↑↓ Enter, or a number: open an app   s another account   o sign out   q quit",
                "↑↓ Enter, or a number: open an app   s sign in   u switch account   q quit",
                "↑↓ Enter, or a number: open an app   s sign in   q quit",
            ]
        );
    }

    /// WHERE THE VAULT HAS AN ACCOUNT TO SWITCH TO, the words in the rooms
    /// of a terminal of 100 and of 80 columns, each with no way back and
    /// with a way back to `shop`: the widest wording that fits, `u` named
    /// in it. At 100 columns with no way back somebody signed in still
    /// reads "s another account". THE FAULTS: the widest wording in a
    /// narrower room; the narrowest where a wider one fits; `o sign out`
    /// named where nobody is signed in.
    #[test]
    fn with_an_account_to_switch_to_the_home_screens_keys_are_the_widest_that_fit_the_room() {
        let rooms = [
            screen::hint_room(100, "Ctrl-C leaves"),
            screen::hint_room(100, "F1 back to shop  Ctrl-C leaves"),
            screen::hint_room(80, "Ctrl-C leaves"),
            screen::hint_room(80, "F1 back to shop  Ctrl-C leaves"),
        ];
        let worded = |signed_in: bool| rooms.map(|room| home_hint(room, signed_in, true));
        assert_eq!(
            (worded(true), worded(false)),
            (
                [
                    "↑↓ Enter or a number: open   u switch   s another account   o sign out   q quit",
                    "↑↓ Enter: open   u switch   s account   o sign out   q quit",
                    "↑↓ Enter: open   u switch   s account   o sign out   q quit",
                    "↑↓ Enter: open   u   s   o sign out   q quit",
                ]
                .map(String::from),
                [
                    "↑↓ Enter, or a number: open an app   s sign in   u switch account   q quit",
                    "↑↓ Enter or a number: open   s sign in   u switch   q quit",
                    "↑↓ Enter or a number: open   s sign in   u switch   q quit",
                    "↑↓ Enter: open   s sign in   u switch   q quit",
                ]
                .map(String::from),
            )
        );
    }

    /// ON THE SCREEN, at 80 and at 100 columns, with no way back and with
    /// one, where somebody is signed in and where nobody is: the foot of
    /// the screen names the home screen's keys whole, beside the client's
    /// own corner. (This test's vault holds no key: `u` does not act and is
    /// not named.) THE FAULTS: as for the two tests above.
    #[test]
    fn the_bar_names_the_home_screens_keys_whole_at_80_and_100_columns_with_and_without_a_way_back()
    {
        const LEAVE: &str = "Ctrl-C leaves";
        const BACK: &str = "F1 back to shop  Ctrl-C leaves";
        let named = |user: &str, cols: u16, back: bool| {
            let name = format!("tui-keys-{user}-{cols}-{back}");
            let (driver, _home, app) = at_the_list(&name, user, cols, back);
            keys_named(&app, &driver, if back { BACK } else { LEAVE })
        };
        assert_eq!(
            [
                named("alice", 80, false),
                named("alice", 100, false),
                named("alice", 80, true),
                named("alice", 100, true),
                named("", 80, false),
                named("", 100, false),
                named("", 80, true),
                named("", 100, true),
            ],
            [
                "↑↓ Enter or a number: open   s account   o sign out   q quit",
                "↑↓ Enter, or a number: open an app   s another account   o sign out   q quit",
                "↑↓ Enter: open   s   o sign out   q quit",
                "↑↓ Enter or a number: open   s account   o sign out   q quit",
                "↑↓ Enter, or a number: open an app   s sign in   q quit",
                "↑↓ Enter, or a number: open an app   s sign in   q quit",
                "↑↓ Enter: open   s sign in   q quit",
                "↑↓ Enter, or a number: open an app   s sign in   q quit",
            ]
        );
    }

    /// ON THE SCREEN `u` IS NAMED WHERE THE VAULT HAS AN ACCOUNT TO SWITCH
    /// TO, AND ONLY THERE. alice is signed in, at 100 columns: with her own
    /// key alone in the vault the bar does not name `u`; with a key of
    /// carla beside it, it does. THE FAULT: the bar not told what the
    /// vault has.
    #[test]
    fn on_psicls_own_list_the_bar_names_u_only_where_the_vault_has_an_account_to_switch_to() {
        let named = |name: &str, other: Option<&str>| {
            let (mut driver, home, app) = at_the_list(name, "alice", 100, false);
            crate::driver::tests::has_a_locked_key(&mut driver, &home);
            if let Some(other) = other {
                driver.vault().generate(other, "a passphrase").unwrap();
            }
            keys_named(&app, &driver, "Ctrl-C leaves")
        };
        assert_eq!(
            [
                named("tui-u-alone", None),
                named("tui-u-carla", Some("carla"))
            ],
            [
                "↑↓ Enter, or a number: open an app   s another account   o sign out   q quit",
                "↑↓ Enter or a number: open   u switch   s another account   o sign out   q quit",
            ]
        );
    }

    /// A terminal of 100 columns at psicl's own list of the apps `listed`,
    /// alice signed in. `open`: those open behind the list; the person came
    /// to the list from the first of them by the home key.
    fn at_a_list_of(
        name: &str,
        listed: &[&str],
        open: &[&str],
    ) -> (Driver, crate::driver::tests::OwnHome, App) {
        let dir =
            std::env::temp_dir().join(format!("psicl-driver-test-{}-{name}", std::process::id()));
        let (mut driver, _plugin, home) =
            crate::driver::tests::a_driver_at(dir, true, "alice", "shop");
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        let listed = listed.iter().map(|app| app.to_string()).collect();
        let mut app = App::new(
            &mut driver,
            1,
            false,
            listed,
            KeyTrial::Due,
            "psibase.test",
            (100, 24),
        );
        for view in open {
            driver.open_view(1, view, Box::new(Fake::default()));
        }
        app.open = open.iter().map(|app| app.to_string()).collect();
        if let Some(front) = open.first() {
            app.front = Some(front.to_string());
            app.settle(&mut driver);
            press(&mut app, &mut driver, &["F1"]);
        }
        (driver, home, app)
    }

    /// The rows of psicl's own list as the screen has them, from its first
    /// column on.
    fn rows_read(app: &App, driver: &Driver) -> Vec<String> {
        let text = app.grid(driver).to_text();
        text.lines()
            .skip_while(|line| !line.trim_start().starts_with("Your apps"))
            .skip(1)
            .take_while(|line| !line.trim_start().starts_with("Accounts: "))
            .filter(|line| !line.trim().is_empty())
            .map(String::from)
            .collect()
    }

    /// ON PSICL'S OWN LIST AN APP READS BY THE NAME A PERSON KNOWS IT BY,
    /// which the one list of names gives (psibase_client_plugin's apps.txt),
    /// never by its account's name where it has one there: the four apps
    /// psicl looks at unasked, handed over as an open hands them, read
    /// Wallet, Files, Accounts, Sign-in & security. THE FAULT: a row drawn
    /// by the account's name.
    #[test]
    fn on_psicls_own_list_an_app_reads_by_the_name_a_person_knows_it_by() {
        let listed = ["tokens", "ipfs", "accounts", "auth-sig"];
        let (driver, _home, app) = at_a_list_of("tui-rows-named", &listed, &[]);
        assert_eq!(
            rows_read(&app, &driver),
            [
                "  ▸ 1  Wallet",
                "    2  Files",
                "    3  Accounts",
                "    4  Sign-in & security",
            ]
        );
    }

    /// WHAT THE LIST SAYS OF AN APP THAT IS OPEN STANDS TWO CELLS AFTER THE
    /// LONGEST NAME SHOWN, IN ONE COLUMN IN EVERY ROW: the wallet and the
    /// sign-in app are open, and the second's name is 18 letters. THE FAULT:
    /// the names' column 14 cells wide whatever the names are, so that the
    /// long name runs into what is said of it.
    #[test]
    fn what_the_list_says_of_an_open_app_stands_clear_of_the_longest_name_in_one_column() {
        let listed = ["tokens", "auth-sig"];
        let (driver, _home, app) = at_a_list_of("tui-rows-open", &listed, &listed);
        assert_eq!(
            rows_read(&app, &driver),
            [
                "  ▸ 1  Wallet              open, live in the background",
                "    2  Sign-in & security  open, live in the background",
            ]
        );
    }

    /// A LIST OF SHORT NAMES KEEPS ITS NAMES' COLUMN OF 14 CELLS: what is
    /// said of an open app starts where it did before the column followed
    /// the names. THE FAULT: the column two cells wider than the longest
    /// name and no wider.
    #[test]
    fn a_list_of_short_names_keeps_its_names_column_of_14_cells() {
        let listed = ["bank", "shop"];
        let (driver, _home, app) = at_a_list_of("tui-rows-short", &listed, &listed);
        assert_eq!(
            rows_read(&app, &driver),
            [
                "  ▸ 1  bank          open, live in the background",
                "    2  shop          open, live in the background",
            ]
        );
    }

    /// THE NAMES' COLUMN KEEPS ITS PLACE WHILE A LONG LIST SCROLLS: its width
    /// is counted over every row of the list, in view or not. Three apps in
    /// a window of two rows, the wallet and the files app open: with the
    /// 18-letter name scrolled out, and with it in view, what is said of an
    /// open app stands in the same column. THE FAULT: the width counted over
    /// the rows in view.
    #[test]
    fn the_names_column_keeps_its_place_while_the_list_scrolls() {
        let listed = ["tokens", "ipfs", "auth-sig"];
        let (mut driver, _home, mut app) = at_a_list_of("tui-rows-scroll", &listed, &listed[..2]);
        app.resize(&mut driver, (100, 10));
        let before = rows_read(&app, &driver);
        press(&mut app, &mut driver, &["Down", "Down"]);
        assert_eq!(
            [before, rows_read(&app, &driver)],
            [
                [
                    "  ▸ 1  Wallet              open, live in the background",
                    "    2  Files               open, live in the background",
                ],
                [
                    "    2  Files               open, live in the background",
                    "  ▸ 3  Sign-in & security",
                ],
            ]
        );
    }

    /// THE CLIENT'S BAR NAMES THE APP IN FRONT AS THE LIST DOES: the sign-in
    /// app (the account `auth-sig`) reads "Sign-in & security" on its row,
    /// and on the bar when it is in front. THE FAULT: the bar by the
    /// account's name.
    #[test]
    fn the_bar_names_the_app_in_front_as_the_list_does() {
        let listed = ["auth-sig"];
        let (mut driver, _home, mut app) = at_a_list_of("tui-bar-named", &listed, &listed);
        let rows = rows_read(&app, &driver);
        press(&mut app, &mut driver, &["F1"]);
        assert_eq!(
            (rows, bar(&app, &driver)),
            (
                vec!["  ▸ 1  Sign-in & security  open, live in the background".to_string()],
                "psicl  Sign-in & security │ alice".to_string()
            )
        );
    }

    /// THE WAY-BACK CORNER NAMES THE APP AS THE LIST DOES: at the list, come
    /// to from the sign-in app, the corner reads "F1 back to Sign-in &
    /// security", and at 100 columns the home screen's keys stand whole
    /// beside it. THE FAULT: the corner by the account's name.
    #[test]
    fn the_way_back_corner_names_the_app_as_the_list_does() {
        let listed = ["auth-sig"];
        let (driver, _home, app) = at_a_list_of("tui-corner-named", &listed, &listed);
        assert_eq!(
            keys_named(
                &app,
                &driver,
                "F1 back to Sign-in & security  Ctrl-C leaves"
            ),
            "↑↓ Enter: open   s account   o sign out   q quit"
        );
    }

    /// A PRESS ON THE BAR LANDS ON WHAT IS DRAWN THERE: with the sign-in app
    /// in front, a press on the last letter of its name as the bar draws it
    /// brings nothing up, and a press on the last cell of the account brings
    /// up the client's sign-in screen. THE FAULT: the bar's regions counted
    /// by the account's name while the bar draws the list's.
    #[test]
    fn a_press_on_the_bar_lands_on_the_name_as_the_bar_draws_it() {
        let listed = ["auth-sig"];
        let (mut driver, _home, mut app) = at_a_list_of("tui-bar-press", &listed, &listed);
        press(&mut app, &mut driver, &["F1"]);
        let text = app.grid(&driver).to_text();
        let drawn = text.lines().next().unwrap_or_default().to_string();
        let cells: Vec<char> = drawn.chars().collect();
        let last_cell_of = |what: &str| {
            let what: Vec<char> = what.chars().collect();
            cells
                .windows(what.len())
                .position(|at| at == what.as_slice())
                .map(|from| (from + what.len() - 1) as u16)
        };
        let name = last_cell_of("Sign-in & security");
        if let Some(x) = name {
            app.mouse(&mut driver, "down", x, 0);
        }
        let on_the_name = app.signin.is_some();
        if let Some(x) = last_cell_of("│ alice @ psibase.test") {
            app.mouse(&mut driver, "down", x, 0);
        }
        assert_eq!(
            (name.is_some(), on_the_name, app.signin.is_some()),
            (true, false, true),
            "{drawn}"
        );
    }

    /// `app` is given with `--dev` from a folder that holds no module: it
    /// does not open, and nothing is asked of a node for it.
    fn has_no_module(driver: &mut Driver, home: &crate::driver::tests::OwnHome, app: &str) {
        driver
            .apps
            .dev
            .insert(app.to_string(), home.0.join("no-module"));
    }

    /// What the client's notice says before its first colon.
    fn notice_begins(app: &App) -> String {
        app.notice.split(':').next().unwrap_or_default().to_string()
    }

    /// WHAT THE CLIENT SAYS ABOUT AN APP THAT DOES NOT OPEN NAMES IT AS THE
    /// LIST DOES: the row "Sign-in & security" is pressed and its app has no
    /// module. THE FAULT: the notice by the account's name.
    #[test]
    fn an_app_that_does_not_open_is_named_as_the_list_names_it() {
        let (mut driver, home, mut app) = at_a_list_of("tui-notice-open", &["auth-sig"], &[]);
        has_no_module(&mut driver, &home, "auth-sig");
        let rows = rows_read(&app, &driver);
        press(&mut app, &mut driver, &["Enter"]);
        assert_eq!(
            (rows, notice_begins(&app)),
            (
                vec!["  ▸ 1  Sign-in & security".to_string()],
                "Sign-in & security could not be opened".to_string()
            )
        );
    }

    /// AN APP A VIEW ASKS FOR THAT IS NOT LISTED IS NAMED AS THE LIST WOULD
    /// NAME IT: the view in front asks, after the person's key, for the
    /// sign-in app, which this terminal does not list. THE FAULT: the notice
    /// by the account's name.
    #[test]
    fn an_app_asked_for_that_has_no_view_is_named_as_the_list_names_it() {
        let (mut driver, _plugin, _home, mut app, shop, _bank) = at_two_views("tui-notice-view");
        press(&mut app, &mut driver, &["x"]);
        will_ask_to_open(&shop, "auth-sig");
        poked(&mut app, &mut driver, "shop");
        assert_eq!(app.notice, "Sign-in & security has no view for a terminal");
    }

    /// AN APP THAT WAS UPDATED ON THE NETWORK AND WHOSE VIEW DOES NOT START
    /// IS NAMED AS THE LIST NAMES IT: the sign-in app is open, its plugin
    /// was started again, and its view has no module now. THE FAULT: the
    /// notice by the account's name.
    #[test]
    fn an_app_updated_whose_view_does_not_start_is_named_as_the_list_names_it() {
        let listed = ["auth-sig"];
        let (mut driver, home, mut app) = at_a_list_of("tui-notice-updated", &listed, &listed);
        has_no_module(&mut driver, &home, "auth-sig");
        driver
            .terminal(1)
            .restarted
            .push_back(("auth-sig".to_string(), true));
        app.settle(&mut driver);
        assert_eq!(
            notice_begins(&app),
            "Sign-in & security was updated, and its view does not start"
        );
    }

    /// THE NOTICE LINE SHOWS THE LAST NOTICE OF AN APP THAT IS NOT IN
    /// FRONT, whatever the app in front said after it. bank's plugin says
    /// `one` and `two` with one delivery; then shop's, whose view is in
    /// front, says `mine`. The terminal's turn shows `bank: two`: of
    /// bank's two the last, and shop's own is not shown over its view
    /// and takes the place of nothing.
    ///
    /// FAULTS CAUGHT (in what the driver keeps for a terminal): an app's
    /// first notice kept in place of its last (`bank: one`); one notice
    /// kept in all, the newest of any app (shop's, which is in front:
    /// the line stays empty).
    #[test]
    fn the_notice_line_shows_the_last_notice_of_an_app_that_is_not_in_front() {
        use psibase_client_plugin::envelope::VIEWS;
        let (mut driver, shops, _home, mut app, _shop, _bank) = at_two_views("tui-notice-last");
        let banks = Fake::default();
        assert!(driver.broker.add_plugin("bank", Box::new(banks.clone())));
        driver.settle();
        let text = |text: &str| psio::to_pssz(&(text.to_string(),));
        banks.will_send(VIEWS, 0, "notice", &text("one"));
        banks.will_send(VIEWS, 0, "notice", &text("two"));
        driver.broker.notify("bank", "poke", vec![]);
        driver.settle();
        shops.will_send(VIEWS, 0, "notice", &text("mine"));
        driver.broker.notify("shop", "poke", vec![]);
        app.settle(&mut driver);
        assert_eq!(app.notice, "bank: two");
    }

    /// NOT UNDER A SCREEN OF THE CLIENT'S OWN, AND NOT FROM A VIEW BROUGHT UP
    /// FOR ANOTHER APP'S DECISION: a view in front, with the person's key,
    /// asks for the sign-in screen and for an app, and nothing comes of it
    /// while a question is open, while its view was brought up for a
    /// decision, or under the notice that the session moved.
    #[test]
    fn a_view_under_a_question_or_brought_up_for_a_decision_or_under_the_moved_notice_is_not_heard()
    {
        let (mut driver, plugin, _home, mut app, shop, bank) = at_two_views("tui-not-heard");
        // What came of what a view asked: the sign-in screen, and the app in front.
        let came = |app: &App| (app.signin.is_some(), app.front.clone().unwrap_or_default());
        let nothing = |front: &str| (false, front.to_string());

        // UNDER A QUESTION: the person's key went to shop, and a question came up for them
        // since. What shop asks now waits for nobody: it is dropped.
        press(&mut app, &mut driver, &["x"]);
        let serving = the_view_asks(&mut driver, &plugin, &shop, 1);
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
        app.settle(&mut driver);
        will_ask_to_sign_in(&shop);
        will_ask_to_open(&shop, "bank");
        poked(&mut app, &mut driver, "shop");
        assert_eq!(
            (driver.question(1).is_some(), came(&app)),
            (true, nothing("shop"))
        );
        press(&mut app, &mut driver, &["Esc"]);

        // BROUGHT UP FOR ANOTHER APP'S DECISION, whatever key it is given: the person is there
        // to decide.
        let decision = |request: &str| psibase_broker::Presentation {
            app: "shop".to_string(),
            route: "decide".to_string(),
            request: request.to_string(),
            asker: "bank".to_string(),
            origin: "bank".to_string(),
        };
        app.open(&mut driver, "bank").unwrap();
        driver.terminal(1).presentations.push_back(decision("r1"));
        app.settle(&mut driver);
        will_ask_to_sign_in(&shop);
        will_ask_to_open(&shop, "bank");
        press(&mut app, &mut driver, &["x"]);
        let presented = app.grid(&driver).to_text();
        assert!(
            presented.contains("You are now in shop") && came(&app) == nothing("shop"),
            "{presented}"
        );
        // (Out of it, undecided: bank is in front again.)
        press(&mut app, &mut driver, &["F1"]);

        // A VIEW BROUGHT UP FOR A DECISION TOOK THE PERSON AWAY: the key the view behind was
        // given before counts no more when it is in front again, though the decision was made
        // with no key of theirs.
        press(&mut app, &mut driver, &["x"]);
        driver.terminal(1).presentations.push_back(decision("r2"));
        app.settle(&mut driver);
        let away = app.front.clone().unwrap_or_default();
        driver.terminal(1).dismissed.push_back(decision("r2"));
        app.settle(&mut driver);
        will_ask_to_sign_in(&bank);
        will_ask_to_open(&bank, "shop");
        poked(&mut app, &mut driver, "bank");
        assert_eq!((away.as_str(), came(&app)), ("shop", nothing("bank")));

        // UNDER THE NOTICE THAT THE SESSION MOVED: the person's key went to bank before the
        // notice came; nothing of bank's comes up under it.
        press(&mut app, &mut driver, &["x"]);
        app.moved("alice signed out".to_string(), "Enter: go on".to_string());
        will_ask_to_sign_in(&bank);
        will_ask_to_open(&bank, "shop");
        poked(&mut app, &mut driver, "bank");
        assert_eq!(came(&app), nothing("bank"));
    }

    /// The app of a view that has its plugin present again, played.
    const ASKS: &str = "asks";

    /// AN APP'S VIEW THAT, TOLD TO PRESENT, HAS ITS PLUGIN PRESENT A NEW
    /// REQUEST, played. The view asks its plugin for a decision when the
    /// host pokes it and each time it is told to present, and the plugin
    /// has the app's view presented for a request it did not name before:
    /// no presentation is the last. THE VIEW HAS AN END OF ITS OWN: once
    /// it was told to present `most` times it asks no more, so that a
    /// turn of the terminal that lasts as long as the two go on ends too,
    /// and says so. (POKED WITH A REQUEST'S NAME, it asks for that one's
    /// decision. What an asking of its own is answered it keeps, and
    /// does nothing more with.)
    struct PresentsAgain {
        most: u64,
        asked: u64,
        /// How often the view was told to present.
        told: std::rc::Rc<std::cell::Cell<u64>>,
        /// What its askings were answered, as the answers came: each
        /// one's kind and its words.
        answered: Answers,
    }

    /// What a played view's askings were answered (kind and words).
    type Answers = std::rc::Rc<std::cell::RefCell<Vec<(String, String)>>>;

    impl psibase_broker::ModuleIo for PresentsAgain {
        fn deliver(
            &mut self,
            envelope: &psibase_client_plugin::envelope::Envelope,
        ) -> Result<Vec<psibase_client_plugin::envelope::Envelope>> {
            let named = match (envelope.in_reply_to, envelope.method.as_str()) {
                (None, "poke") => envelope.body.clone(),
                (None, "present") => {
                    self.told.set(self.told.get() + 1);
                    vec![]
                }
                // (The broker's word that an asking is held for the person
                // is no answer to it.)
                (Some(_), psibase_client_plugin::envelope::HELD) => return Ok(vec![]),
                (Some(_), kind) => {
                    let words = psio::from_pssz::<String>(&envelope.body).unwrap_or_default();
                    self.answered.borrow_mut().push((kind.to_string(), words));
                    return Ok(vec![]);
                }
                _ => return Ok(vec![]),
            };
            if self.told.get() >= self.most {
                return Ok(vec![]);
            }
            self.asked += 1;
            Ok(vec![psibase_client_plugin::envelope::Envelope {
                instance: envelope.instance,
                request: self.asked,
                to: ASKS.to_string(),
                method: "decide".to_string(),
                body: named,
                ..Default::default()
            }])
        }
    }

    /// THE APP'S PLUGIN AS ONE THAT HAS THE PERSON DECIDE, played: for
    /// each decision it is asked for (`decide`) it has the app's view
    /// presented for a request, and once the host took that in it
    /// refuses the asking as one the person has to decide first (the
    /// broker keeps such an asking while the presentation is open). The
    /// request is one it did not name before (`r1`, `r2`, ...), or the
    /// one the asking names. `asked` counts the askings it is delivered.
    fn presents_and_refuses(
        asked: std::rc::Rc<std::cell::Cell<u64>>,
    ) -> Box<dyn psibase_broker::ModuleIo> {
        use crate::driver::tests::{to_the_host, Acting};
        use psibase_client_plugin::envelope::{Envelope, ERROR};
        // (Its calls to the host that are open: the asking each serves, and the request.)
        let mut open = std::collections::HashMap::new();
        Box::new(Acting::of(move |instance, heard: &Envelope| {
            if heard.in_reply_to.is_none() && heard.method == "decide" {
                asked.set(asked.get() + 1);
                let number = asked.get();
                let named = psio::from_pssz::<(String,)>(&heard.body).ok();
                let request = named.map_or_else(|| format!("r{number}"), |(named,)| named);
                open.insert(number, (heard.request, request.clone()));
                let arguments = ("decide".to_string(), request);
                return vec![to_the_host(
                    instance,
                    Some(heard.request),
                    number,
                    "present",
                    psio::to_pssz(&arguments),
                )];
            }
            let presented = heard.in_reply_to.and_then(|call| open.remove(&call));
            let Some((asking, request)) = presented else {
                return vec![];
            };
            let refusal = psibase_client_plugin::Error::needs_user(ASKS, &request, "decide");
            vec![Envelope {
                instance,
                in_reply_to: Some(asking),
                method: ERROR.to_string(),
                body: psio::to_pssz(&refusal.to_string()),
                ..Envelope::default()
            }]
        }))
    }

    /// What such a plugin refuses the asking for `request` with, as a
    /// view is answered it.
    fn refused(request: &str) -> (String, String) {
        let refusal = psibase_client_plugin::Error::needs_user(ASKS, request, "decide");
        (
            psibase_client_plugin::envelope::ERROR.to_string(),
            refusal.to_string(),
        )
    }

    /// alice at a terminal with the views of `shop` and of the app
    /// [`ASKS`] open, `shop` in front. The app's view is `view`, played;
    /// ITS PLUGIN, played here, has the app's view presented for each
    /// decision it is asked for (`decide`), each time for a request it
    /// did not name before (`r1`, `r2`, ...), while it serves the view's
    /// asking; asked for one BY ITS NAME, it has the view presented for
    /// that request, again where it was presented before. With the
    /// driver: the home and the screen.
    fn at_a_view_whose_plugin_presents(
        name: &str,
        view: Box<dyn psibase_broker::ModuleIo>,
    ) -> (Driver, crate::driver::tests::OwnHome, App) {
        use crate::driver::tests::{to_the_host, Acting};
        let mut number = 0u64;
        let plugin = Acting::of(move |instance, heard| {
            if heard.in_reply_to.is_some() || heard.method != "decide" {
                return vec![];
            }
            number += 1;
            let named = psio::from_pssz::<(String,)>(&heard.body).ok();
            let request = named.map_or_else(|| format!("r{number}"), |(named,)| named);
            let arguments = ("decide".to_string(), request);
            vec![to_the_host(
                instance,
                Some(heard.request),
                number,
                "present",
                psio::to_pssz(&arguments),
            )]
        });
        at_a_view_and_its_plugin(name, view, Box::new(plugin))
    }

    /// alice at a terminal with the views of `shop` and of the app
    /// [`ASKS`] open, `shop` in front. The app's view is `view` and its
    /// plugin is `plugin`, both played. With the driver: the home and the
    /// screen.
    fn at_a_view_and_its_plugin(
        name: &str,
        view: Box<dyn psibase_broker::ModuleIo>,
        plugin: Box<dyn psibase_broker::ModuleIo>,
    ) -> (Driver, crate::driver::tests::OwnHome, App) {
        let (mut driver, _plugin, home) = a_driver(name, true);
        driver.attach(1, None, None, crate::keep::Kept::Nothing, 0);
        assert!(driver.broker.add_plugin(ASKS, plugin));
        driver.open_view(1, "shop", Box::new(Fake::default()));
        driver.open_view(1, ASKS, view);
        let listed = vec!["shop".to_string(), ASKS.to_string()];
        let mut app = App::new(
            &mut driver,
            1,
            false,
            listed.clone(),
            KeyTrial::Due,
            "psibase.test",
            (100, 24),
        );
        app.open = listed;
        app.front = Some("shop".to_string());
        app.settle(&mut driver);
        (driver, home, app)
    }

    /// Whether a presentation is queued for the terminal: read from the
    /// driver's own queue for it.
    fn one_is_queued(app: &App, driver: &Driver) -> bool {
        !driver.term(app.seat).presentations.is_empty()
    }

    /// One step of a terminal's own loop, with no limit of its caller's:
    /// what it said; none: it did not come back (within a bound of the
    /// case's own, far past what a step with nothing to wait for takes).
    async fn steps(app: &mut App, driver: &mut Driver) -> Option<bool> {
        let step = app.step(driver, crate::driver::NO_LIMIT);
        tokio::time::timeout(Duration::from_secs(20), step)
            .await
            .ok()
    }

    /// A VIEW WHOSE PLUGIN PRESENTS A NEW REQUEST EACH TIME THE VIEW IS
    /// TOLD TO PRESENT IS TOLD ONCE A TURN OF ITS TERMINAL, AND THE NEXT
    /// TURN COMES WITH NOTHING WAITED FOR. The turn in which the first
    /// presentation is shown leaves the second queued. The terminal says
    /// so twice over: by what is queued for it
    /// ([`App::presentation_queued`]), and by its mark, since the burst
    /// that queued it was one that turn carried ([`App::carried`]); both
    /// loops that step for a terminal ask both. The terminal's own step,
    /// given no limit, comes back, has shown the second and says that
    /// something happened. BETWEEN TWO
    /// TURNS A KEY IS TAKEN: the home key ends the presentation that is
    /// shown, and the one that is queued with it; the person is where
    /// they were, and the view is told nothing. Poked once more, the
    /// view is told once a turn to its own end, where nothing is queued.
    /// (The driver looks at its modules on no clock here, whatever the
    /// environment sets for it: a wait the step's fault leaves is ended
    /// by nothing else inside the bound.)
    ///
    /// FAULTS CAUGHT: the presentations taken until none is queued (the
    /// view is told to its own end in the first turn); the terminal's
    /// step keeping its caller's limit after a turn that left one
    /// queued, asking neither what is queued nor its mark (it does not
    /// come back); the step saying only what the
    /// driver's step and the sign-in screen brought (`false` for a turn
    /// that showed a presentation); the home key not ending the
    /// presentation that is shown; the home key ending only that one
    /// (the queued one comes up in the key's own turn).
    #[tokio::test]
    async fn a_view_whose_plugin_presents_anew_each_time_is_told_to_present_once_a_turn() {
        let most = 5;
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let view = PresentsAgain {
            most,
            asked: 0,
            told: told.clone(),
            answered: Answers::default(),
        };
        let (mut driver, _home, mut app) =
            at_a_view_whose_plugin_presents("tui-presents-again", Box::new(view));
        crate::driver::tests::checks_its_modules_on_no_clock(&mut driver);
        let at_rest = one_is_queued(&app, &driver);
        // THE FIRST TURN (the view is poked, with no key of the person's).
        poked(&mut app, &mut driver, ASKS);
        assert_eq!((told.get(), one_is_queued(&app, &driver)), (1, true));
        // THE TERMINAL'S OWN STEP, with no limit.
        let stepped = steps(&mut app, &mut driver).await;
        assert_eq!(
            (stepped, told.get(), one_is_queued(&app, &driver)),
            (Some(true), 2, true)
        );
        // THE HOME KEY, between two turns.
        press(&mut app, &mut driver, &["F1"]);
        let left = app.left.contains(&(ASKS.to_string(), "r2".to_string()));
        assert_eq!(
            (left, told.get(), app.front.as_deref()),
            (true, 2, Some("shop"))
        );
        // TO THE VIEW'S OWN END (it is poked once more).
        poked(&mut app, &mut driver, ASKS);
        let third = (told.get(), one_is_queued(&app, &driver));
        let fourth = (steps(&mut app, &mut driver).await, told.get());
        let fifth = (steps(&mut app, &mut driver).await, told.get());
        // (And none is queued where none is: before the first, after the last.)
        let none = (at_rest, one_is_queued(&app, &driver));
        assert_eq!(
            (third, fourth, fifth, none),
            (
                (3, true),
                (Some(true), 4),
                (Some(true), most),
                (false, false)
            )
        );
    }

    /// A VIEW THAT TELLS ITS PLUGIN WHEN AN ASKING OF ITS IS REFUSED, AND
    /// THE PLUGIN THAT SAYS A NOTICE THEN, played. Poked with a request's
    /// name the view asks for that decision; its plugin has the app's
    /// view presented for it and refuses the asking as the person's to
    /// decide first. When the asking is answered with that refusal, the
    /// view tells the plugin, and the plugin says to the app's views, as a
    /// notice, how often it was told: `done 1`, `done 2`, ...
    fn a_view_that_tells_of_each_refusal_and_its_plugin() -> (
        Box<dyn psibase_broker::ModuleIo>,
        Box<dyn psibase_broker::ModuleIo>,
    ) {
        use crate::driver::tests::{to_the_host, Acting};
        use psibase_client_plugin::envelope::{Envelope, ERROR, OK, VIEWS};
        let mut asked = 0u64;
        let view = Acting::of(move |instance, heard: &Envelope| {
            let (method, body) = match (heard.in_reply_to, heard.method.as_str()) {
                (None, "poke") => ("decide", heard.body.clone()),
                (Some(_), ERROR) => ("tell", vec![]),
                _ => return vec![],
            };
            asked += 1;
            vec![Envelope {
                instance,
                request: asked,
                to: ASKS.to_string(),
                method: method.to_string(),
                body,
                ..Envelope::default()
            }]
        });
        let (mut calls, mut told) = (0u64, 0u64);
        let mut open = std::collections::HashMap::new();
        let plugin = Acting::of(move |instance, heard: &Envelope| {
            let reply = |to: u64, method: &str, body: Vec<u8>| Envelope {
                instance,
                in_reply_to: Some(to),
                method: method.to_string(),
                body,
                ..Envelope::default()
            };
            match (heard.in_reply_to, heard.method.as_str()) {
                (None, "decide") => {
                    calls += 1;
                    let (request,) = psio::from_pssz::<(String,)>(&heard.body).unwrap();
                    open.insert(calls, (heard.request, request.clone()));
                    let arguments = psio::to_pssz(&("decide".to_string(), request));
                    let serving = Some(heard.request);
                    vec![to_the_host(instance, serving, calls, "present", arguments)]
                }
                (None, "tell") => {
                    told += 1;
                    let notice = Envelope {
                        instance,
                        to: VIEWS.to_string(),
                        method: "notice".to_string(),
                        body: psio::to_pssz(&(format!("done {told}"),)),
                        ..Envelope::default()
                    };
                    vec![reply(heard.request, OK, vec![]), notice]
                }
                (Some(call), _) => {
                    let Some((asking, request)) = open.remove(&call) else {
                        return vec![];
                    };
                    let refusal =
                        psibase_client_plugin::Error::needs_user(ASKS, &request, "decide");
                    vec![reply(asking, ERROR, psio::to_pssz(&refusal.to_string()))]
                }
                _ => vec![],
            }
        });
        (Box::new(view), Box::new(plugin))
    }

    /// WHAT A BURST INSIDE A TERMINAL'S OWN TURN BRINGS FOR THAT TERMINAL
    /// IS ACTED ON WITH NOTHING WAITED FOR, AND THE STEP AFTER THAT WAITS
    /// AS BEFORE (a session with the driver to itself). The person left
    /// the app's request `r1` (the home key); the refusal its view was
    /// answered made the plugin say `done 1`, which the key's own turn
    /// shows on the notice line. The view asks for `r1` again, and it is
    /// queued. THE TERMINAL'S STEP takes it in its turn: it is one the
    /// person left, so the turn ends it again, and the burst it carries
    /// there hands the view its refusal and brings the plugin's `done 2`.
    /// The turn looked at what it heard before it took what was queued,
    /// and after that burst nothing is left to carry. THE NEXT STEP,
    /// given no limit, comes back, says that something happened, and the
    /// notice line says `done 2`. THE STEP AFTER IT has nothing to do: it
    /// lasts as long as its caller said and says that nothing happened.
    ///
    /// (The driver looks at its modules on no clock here, so that nothing
    /// but the terminal ends the wait; the bound is for the fault alone.)
    ///
    /// FAULTS CAUGHT: the terminal's step keeping its caller's limit
    /// after a turn whose burst carried something (it does not come back:
    /// the notice is shown only when something else comes); that step
    /// saying only what the driver's step and the sign-in screen brought
    /// (`false` for a turn that showed the notice); the terminal saying
    /// so of a turn for as long as it lives (no step waits again).
    #[tokio::test]
    async fn what_a_burst_inside_a_terminals_own_turn_brings_is_acted_on_with_nothing_waited_for() {
        let (view, plugin) = a_view_that_tells_of_each_refusal_and_its_plugin();
        let (mut driver, _home, mut app) = at_a_view_and_its_plugin("tui-own-turn", view, plugin);
        crate::driver::tests::checks_its_modules_on_no_clock(&mut driver);
        let r1 = || psio::to_pssz(&("r1".to_string(),));
        // THE PERSON LEAVES `r1`.
        driver.tell_view(1, ASKS, "poke", r1());
        app.settle(&mut driver);
        press(&mut app, &mut driver, &["F1"]);
        let left = (shown(&app), app.notice.clone());
        // THE VIEW ASKS AGAIN, and the terminal steps: twice, with no limit.
        driver.tell_view(1, ASKS, "poke", r1());
        driver.settle();
        let queued = one_is_queued(&app, &driver);
        let first = steps(&mut app, &mut driver).await;
        let second = steps(&mut app, &mut driver).await;
        assert_eq!(
            (left, queued, first, second, app.notice.as_str()),
            (
                (None, format!("{ASKS}: done 1")),
                true,
                Some(true),
                Some(true),
                "asks: done 2"
            )
        );
        // AND ONCE MORE, with a limit: nothing is left that ends it sooner.
        let (began, limit) = (Instant::now(), Duration::from_millis(400));
        let third = app.step(&mut driver, limit).await;
        assert_eq!((third, began.elapsed() >= limit), (false, true));
    }

    /// A TERMINAL SAYS THAT ITS TURN CARRIED SOMETHING ALSO WHERE THE
    /// BURST ITS TURN BEGINS WITH DID, AND SAYS IT ANEW EACH TURN
    /// ([`App::carried`]). At rest a turn carries nothing, and the
    /// terminal says so. Then the app's view, played, is poked with no
    /// burst after it, and tells its plugin something at that; the
    /// plugin says a notice to the app's views. The burst the terminal's
    /// next turn begins with carries all of it, and nothing is queued
    /// for the terminal: the turn carries no other burst. The terminal
    /// says that its turn carried something (in a broker process that
    /// burst can bring something for a terminal whose turn was before).
    /// The turn after that carries nothing again, and the terminal says
    /// so.
    ///
    /// FAULTS CAUGHT: only the bursts inside a turn counted, and not the
    /// one it begins with; the mark never cleared (what one turn carried
    /// is said of every later one).
    #[tokio::test]
    async fn a_terminal_says_of_each_turn_anew_whether_a_burst_in_it_carried_anything() {
        let (_, plugin) = a_view_that_tells_of_each_refusal_and_its_plugin();
        let view = Fake::default();
        let played = Box::new(view.clone());
        let (mut driver, _home, mut app) =
            at_a_view_and_its_plugin("tui-turn-carried", played, plugin);
        app.after(&mut driver).await;
        let at_rest = app.carried();
        view.will_send(ASKS, 1, "tell", &[]);
        driver.tell_view(1, ASKS, "poke", vec![]);
        app.after(&mut driver).await;
        let carried = (app.carried(), app.notice.clone());
        app.after(&mut driver).await;
        assert_eq!(
            (at_rest, carried, app.carried()),
            (false, (true, format!("{ASKS}: done 1")), false)
        );
    }

    /// A PRESENTATION THAT IS QUEUED FOR A TERMINAL BRINGS ITS TURN,
    /// WHOEVER QUEUED IT ([`App::presentation_queued`]). At rest the
    /// terminal's turn carries nothing: its mark is not set, and nothing
    /// is queued for it. THE APP'S VIEW ASKS FOR A DECISION IN A BURST OF
    /// THE DRIVER'S OWN, which no turn of a terminal carries (so it is
    /// where the driver's step, having queued one, is given up for
    /// something else its loop waited on): the presentation is queued,
    /// and the terminal's mark says nothing of it. THE TERMINAL'S OWN
    /// STEP, given no limit, comes back, has shown the presentation and
    /// says that something happened. Then nothing is queued and no mark
    /// is set (the played view does nothing when it is told to present):
    /// A STEP LASTS AS LONG AS ITS CALLER SAID, and says that nothing
    /// happened.
    ///
    /// (The driver looks at its modules on no clock here, so that nothing
    /// but the terminal ends the wait; the bound is for the fault alone.)
    ///
    /// FAULTS CAUGHT: the terminal's step asking its mark alone (it
    /// keeps its caller's limit and does not come back: the presentation
    /// is shown only when something else comes); that step saying only
    /// what the driver's step and the sign-in screen brought (`false`
    /// for the turn that showed the presentation); the terminal saying
    /// that one is queued where none is (no step waits again).
    #[tokio::test]
    async fn a_presentation_queued_by_no_turn_of_a_terminal_is_shown_by_its_next_step() {
        let view = Fake::default();
        let played = Box::new(view.clone());
        let plugin = presents_and_refuses(Default::default());
        let (mut driver, _home, mut app) =
            at_a_view_and_its_plugin("tui-queued-by-no-turn", played, plugin);
        crate::driver::tests::checks_its_modules_on_no_clock(&mut driver);
        // AT REST: a turn that carries nothing.
        app.after(&mut driver).await;
        let at_rest = (app.carried(), one_is_queued(&app, &driver), shown(&app));
        // A BURST OF THE DRIVER'S OWN queues one: no terminal has a turn.
        asks_for(&mut driver, &view, 1, "r1", 1);
        let queued = (app.carried(), one_is_queued(&app, &driver), shown(&app));
        // THE TERMINAL'S OWN STEP, with no limit.
        let first = steps(&mut app, &mut driver).await;
        assert_eq!(
            (at_rest, queued, first, shown(&app)),
            (
                (false, false, None),
                (false, true, None),
                Some(true),
                Some(r1())
            )
        );
        // NOTHING IS QUEUED NOW AND NO MARK IS SET: a step lasts as long as its caller said.
        let after = (app.carried(), one_is_queued(&app, &driver));
        let (began, limit) = (Instant::now(), Duration::from_millis(400));
        let second = app.step(&mut driver, limit).await;
        assert_eq!(
            (after, second, began.elapsed() >= limit),
            ((false, false), false, true)
        );
    }

    /// What a home key's case sees of the app [`ASKS`] beside the screen.
    struct Seen {
        /// How often the app's view was told to present.
        told: std::rc::Rc<std::cell::Cell<u64>>,
        /// What the view's askings were answered.
        answered: Answers,
        /// How many askings the app's plugin was delivered.
        asked: std::rc::Rc<std::cell::Cell<u64>>,
    }

    /// WHERE THE HOME KEY'S CASES BEGIN. The view of the case above, with
    /// an end of its own far past these cases, and its app's plugin as
    /// one that has the person decide ([`presents_and_refuses`]). The
    /// view was poked, with no key of the person's, and the terminal
    /// stepped once: THE APP'S SECOND PRESENTATION IS SHOWN AND ITS THIRD
    /// IS QUEUED, over `shop`, where the person was. The broker keeps the
    /// asking of each while its presentation is open; the first, which
    /// the second took the place of, is answered.
    async fn while_one_is_shown_and_the_next_is_queued(
        name: &str,
    ) -> (Driver, crate::driver::tests::OwnHome, App, Seen) {
        let seen = Seen {
            told: Default::default(),
            answered: Default::default(),
            asked: Default::default(),
        };
        let view = PresentsAgain {
            most: 16,
            asked: 0,
            told: seen.told.clone(),
            answered: seen.answered.clone(),
        };
        let plugin = presents_and_refuses(seen.asked.clone());
        let (mut driver, home, mut app) = at_a_view_and_its_plugin(name, Box::new(view), plugin);
        poked(&mut app, &mut driver, ASKS);
        steps(&mut app, &mut driver).await;
        (driver, home, app, seen)
    }

    /// The presentation that is shown: its app and its request.
    fn shown(app: &App) -> Option<String> {
        let (shown, _) = app.presenting.as_ref()?;
        Some(format!("{} {}", shown.app, shown.request))
    }

    /// THE HOME KEY LEADS OUT OF A VIEW WHOSE PLUGIN PRESENTS A NEW
    /// REQUEST EACH TIME THE VIEW IS TOLD TO PRESENT, AND THE NEXT HOME
    /// KEY LEADS HOME. While the app's second presentation is shown its
    /// third is queued. THE HOME KEY ends both: nothing is shown and
    /// nothing is queued, the view is told nothing more, and the person
    /// is where they were, in `shop`. THE HOME KEY ONCE MORE: home.
    ///
    /// FAULT CAUGHT: the home key ending only the presentation that is
    /// shown (the queued one comes up in the key's own turn and brings
    /// the next: the app's view is in front after each home key, and
    /// home is not reached).
    #[tokio::test]
    async fn the_home_key_leads_out_of_a_view_whose_plugin_presents_anew_each_time_it_is_told_to() {
        let (mut driver, _home, mut app, seen) =
            while_one_is_shown_and_the_next_is_queued("tui-home-key-out").await;
        let before = (shown(&app), one_is_queued(&app, &driver));
        // THE HOME KEY.
        press(&mut app, &mut driver, &["F1"]);
        let after = (shown(&app), one_is_queued(&app, &driver));
        let (told, out) = (seen.told.get(), app.front.clone());
        // THE HOME KEY ONCE MORE.
        press(&mut app, &mut driver, &["F1"]);
        assert_eq!(
            (before, after, told, out.as_deref(), app.front.as_deref()),
            (
                (Some(format!("{ASKS} r2")), true),
                (None, false),
                2,
                Some("shop"),
                None
            )
        );
    }

    /// WHAT THE HOME KEY ENDS WHILE IT IS QUEUED IS ENDED UNDECIDED, AS
    /// THE ONE THAT IS SHOWN IS. The view's three askings, each kept for
    /// its presentation, are each answered with the plugin's own refusal
    /// as it was (the person has to decide): the first when the second
    /// took its place, the second and the third by the home key. THE
    /// PLUGIN IS ASKED NOTHING MORE: three askings were delivered to it,
    /// and no answer is made in the person's name.
    ///
    /// FAULT CAUGHT: the home key ending what is queued as one whose
    /// decision is made (the asking is delivered to the plugin once
    /// more, which presents another request, and the asking's answer is
    /// the refusal for that one).
    #[tokio::test]
    async fn what_the_home_key_ends_while_it_is_queued_is_ended_undecided() {
        let (mut driver, _home, mut app, seen) =
            while_one_is_shown_and_the_next_is_queued("tui-home-key-undecided").await;
        press(&mut app, &mut driver, &["F1"]);
        let answered = seen.answered.borrow().clone();
        assert_eq!(
            (answered, seen.asked.get()),
            (vec![refused("r1"), refused("r2"), refused("r3")], 3)
        );
    }

    /// THE HOME KEY ENDS ONLY WHAT THE SAME APP HAS QUEUED, AND ONLY FOR
    /// ITS OWN TERMINAL. While the app's second presentation is shown and
    /// its third is queued, a presentation of `shop`'s is queued behind
    /// it for the same terminal, and one of the app's own is queued for
    /// another terminal. THE HOME KEY (Ctrl-G here): `shop`'s comes up in
    /// its turn, which is the key's own, and is the one that is shown;
    /// the app's view is told nothing more. And the other terminal's is
    /// queued there as before.
    ///
    /// FAULTS CAUGHT: the home key ending everything that is queued for
    /// its terminal (nothing is shown after it); the home key ending
    /// what the app has queued for another terminal too.
    #[tokio::test]
    async fn the_home_key_ends_only_what_the_same_app_has_queued_for_its_own_terminal() {
        let (mut driver, _home, mut app, seen) =
            while_one_is_shown_and_the_next_is_queued("tui-home-key-only").await;
        let queued = |app: &str, request: &str| psibase_broker::Presentation {
            app: app.to_string(),
            route: "decide".to_string(),
            request: request.to_string(),
            asker: "bank".to_string(),
            origin: "bank".to_string(),
        };
        driver
            .terminal(1)
            .presentations
            .push_back(queued("shop", "s1"));
        driver.attach(2, None, None, crate::keep::Kept::Nothing, 0);
        driver
            .terminal(2)
            .presentations
            .push_back(queued(ASKS, "t1"));
        // THE HOME KEY.
        let home_key = Key {
            code: "g".to_string(),
            ctrl: true,
            alt: false,
        };
        app.key(&mut driver, home_key);
        // ANOTHER APP'S comes up in its turn.
        assert_eq!(
            (shown(&app).as_deref(), seen.told.get()),
            (Some("shop s1"), 2)
        );
        // ANOTHER TERMINAL'S is not touched.
        let there = driver.term(2).presentations.iter();
        let there: Vec<&str> = there.map(|queued| queued.request.as_str()).collect();
        assert_eq!(there, ["t1"]);
    }

    /// NOTHING OF THE HOME KEY IS KEPT AFTER IT. The key ended the app's
    /// third presentation while it was queued. The person opens the app
    /// again, its view asks for that request's decision by its name, its
    /// plugin presents it again, and IT IS SHOWN: the view is told to
    /// present once more. (The second, which was shown when the key was
    /// pressed, is among those the person left, as any that a person
    /// leaves is.)
    ///
    /// FAULT CAUGHT: what the home key ends while it is queued kept
    /// among those the person left (presented again, it is ended again
    /// and not shown).
    #[tokio::test]
    async fn what_the_home_key_ends_while_it_is_queued_is_shown_when_its_plugin_presents_it_again()
    {
        let (mut driver, _home, mut app, seen) =
            while_one_is_shown_and_the_next_is_queued("tui-home-key-nothing-kept").await;
        press(&mut app, &mut driver, &["F1"]);
        let left: Vec<&str> = app.left.iter().map(|(_, left)| left.as_str()).collect();
        let left = left.join(" ");
        // THE PERSON OPENS THE APP AGAIN, and its view asks for the third by its name.
        app.open(&mut driver, ASKS).unwrap();
        driver.tell_view(1, ASKS, "poke", psio::to_pssz(&("r3".to_string(),)));
        app.settle(&mut driver);
        assert_eq!(
            (left.as_str(), shown(&app), seen.told.get()),
            ("r1 r2", Some(format!("{ASKS} r3")), 3)
        );
    }

    /// AN APP'S VIEW THAT ASKS AGAIN EACH TIME ITS ASKING IS REFUSED,
    /// played: it asks its plugin for a decision when the host pokes it,
    /// and again each time an asking of its own is answered with a
    /// refusal. With a plugin that has the app's view presented and
    /// refuses the asking as the person's to decide, each presentation
    /// that is ended undecided brings the next. THE VIEW HAS AN END OF
    /// ITS OWN: it asks `most` times and no more.
    struct AsksWhenRefused {
        most: u64,
        asked: u64,
    }

    impl psibase_broker::ModuleIo for AsksWhenRefused {
        fn deliver(
            &mut self,
            envelope: &psibase_client_plugin::envelope::Envelope,
        ) -> Result<Vec<psibase_client_plugin::envelope::Envelope>> {
            let asks = match envelope.in_reply_to {
                None => envelope.method == "poke",
                Some(_) => envelope.method == psibase_client_plugin::envelope::ERROR,
            };
            if !asks || self.asked >= self.most {
                return Ok(vec![]);
            }
            self.asked += 1;
            Ok(vec![psibase_client_plugin::envelope::Envelope {
                instance: envelope.instance,
                request: self.asked,
                to: ASKS.to_string(),
                method: "decide".to_string(),
                ..Default::default()
            }])
        }
    }

    /// AN APP WHOSE PLUGIN PRESENTS AGAIN WHEN ITS PRESENTATION IS ENDED
    /// UNDECIDED COMES UP AGAIN AFTER THE HOME KEY. This case says what
    /// the terminal does with such an app, as it is: the home key ends
    /// what the app has shown and queued at that moment, and nothing is
    /// kept after the key that tells the app's next presentation from a
    /// new one of any app's. The app's first presentation is shown, over
    /// `shop`. THE HOME KEY ends it, undecided: the view's asking is
    /// refused, the view asks again, and the second is queued at that
    /// moment, so the key ends it too; the view asks a third time in the
    /// key's own turn, and THE THIRD IS SHOWN: the app's view is in
    /// front after the home key.
    ///
    /// FAULT CAUGHT: the home key ending only the presentation that is
    /// shown (the second is the one that is shown after it, and its
    /// plugin was asked twice).
    #[test]
    fn an_app_whose_plugin_presents_again_when_its_presentation_is_ended_comes_up_again_after_the_home_key(
    ) {
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let view = AsksWhenRefused { most: 16, asked: 0 };
        let plugin = presents_and_refuses(asked.clone());
        let (mut driver, _home, mut app) =
            at_a_view_and_its_plugin("tui-home-key-again", Box::new(view), plugin);
        poked(&mut app, &mut driver, ASKS);
        let before = (shown(&app), one_is_queued(&app, &driver));
        // THE HOME KEY.
        press(&mut app, &mut driver, &["F1"]);
        assert_eq!(
            (before, app.front.as_deref(), shown(&app), asked.get()),
            (
                (Some(format!("{ASKS} r1")), false),
                Some(ASKS),
                Some(format!("{ASKS} r3")),
                3
            )
        );
    }

    /// AN APP'S VIEW THAT HAS ITS PLUGIN PRESENT A NEW REQUEST EACH TIME
    /// THE VIEW IS TOLD ITS SIZE, played: it asks its plugin for a
    /// decision at each `resize`. A view is told its size whenever it is
    /// brought to the front ([`App::open`]), so each presentation of the
    /// app's brings the next one with it. THE VIEW HAS AN END OF ITS OWN:
    /// it asks `most` times and no more, so that a turn of the terminal
    /// in which every one of them is shown ends too, and says so.
    /// (POKED WITH A REQUEST'S NAME, it asks for that one's decision
    /// once more, whatever it asked before.)
    struct AsksAtItsSize {
        most: u64,
        asked: u64,
        /// How often the view was told to present.
        told: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl psibase_broker::ModuleIo for AsksAtItsSize {
        fn deliver(
            &mut self,
            envelope: &psibase_client_plugin::envelope::Envelope,
        ) -> Result<Vec<psibase_client_plugin::envelope::Envelope>> {
            match (envelope.in_reply_to, envelope.method.as_str()) {
                (None, "resize") if self.asked < self.most => {
                    self.asked += 1;
                    Ok(vec![psibase_client_plugin::envelope::Envelope {
                        instance: envelope.instance,
                        request: self.asked,
                        to: ASKS.to_string(),
                        method: "decide".to_string(),
                        ..Default::default()
                    }])
                }
                (None, "poke") => {
                    self.asked += 1;
                    Ok(vec![psibase_client_plugin::envelope::Envelope {
                        instance: envelope.instance,
                        request: self.asked,
                        to: ASKS.to_string(),
                        method: "decide".to_string(),
                        body: envelope.body.clone(),
                        ..Default::default()
                    }])
                }
                (None, "present") => {
                    self.told.set(self.told.get() + 1);
                    Ok(vec![])
                }
                _ => Ok(vec![]),
            }
        }
    }

    /// A VIEW WHOSE PLUGIN PRESENTS A NEW REQUEST EACH TIME THE VIEW
    /// COMES TO THE FRONT IS TOLD TO PRESENT ONCE A TURN OF ITS TERMINAL
    /// TOO, AND EVERY REQUEST BUT THE ONE THAT IS SHOWN IS ENDED. The
    /// terminal's size changes, every open view is told, and the view
    /// asks: its plugin presents the first request. Showing it brings the
    /// view to the front, which tells it its size again, and the second
    /// is queued while the first is brought up. It stays queued for the
    /// next turn, and so on to the view's own end: the view is told to
    /// present once a turn, in the order the requests were made; each
    /// one that another takes the place of is ended undecided (the
    /// terminal has it among those its person left); and the last is the
    /// one that is shown.
    ///
    /// FAULTS CAUGHT: a settle made while the terminal takes its
    /// presentations taking them too (all four are shown inside the
    /// first turn, each inside the one before and the first one last:
    /// the view is told to present the first over the others, and none
    /// of those is ended); a presentation that takes another's place
    /// not ending it (none is among those left).
    #[tokio::test]
    async fn a_view_whose_plugin_presents_anew_each_time_the_view_comes_to_the_front_is_told_once_a_turn(
    ) {
        let most = 4;
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let view = AsksAtItsSize {
            most,
            asked: 0,
            told: told.clone(),
        };
        let (mut driver, _home, mut app) =
            at_a_view_whose_plugin_presents("tui-presents-at-size", Box::new(view));
        // THE FIRST TURN: the terminal's size changes, and every open view is told.
        app.resize(&mut driver, (101, 24));
        let first = (told.get(), one_is_queued(&app, &driver));
        // TO THE VIEW'S OWN END, a turn at a time.
        let mut turns = 1;
        while one_is_queued(&app, &driver) && turns < 2 * most {
            steps(&mut app, &mut driver).await;
            turns += 1;
        }
        let mut left: Vec<&str> = app
            .left
            .iter()
            .map(|(_, request)| request.as_str())
            .collect();
        left.sort();
        let shown = app
            .presenting
            .as_ref()
            .map(|(shown, _)| shown.request.as_str());
        assert_eq!(
            (first, turns, told.get(), left.join(" ").as_str(), shown),
            ((1, true), most, most, "r1 r2 r3", Some("r4"))
        );
    }

    /// A TERMINAL REMEMBERS AT MOST [`LEFT_MOST`] REQUESTS AS LEFT
    /// UNDECIDED, THE NEWEST, AND A FORGOTTEN ONE THAT ITS PLUGIN PRESENTS
    /// AGAIN IS SHOWN AGAIN. The view of the case above with a larger end
    /// of its own: two more presentations are left than a terminal
    /// remembers, each because the next took its place, with no key of
    /// the person's. The terminal holds [`LEFT_MOST`] of them, the oldest
    /// first, and the two oldest of all are not among them. Then the
    /// view asks for the decision of the oldest by its name, its plugin
    /// presents that request again, and it is shown: the view is told to
    /// present once more.
    ///
    /// FAULTS CAUGHT: no most (the terminal holds every one that was
    /// left); the newest forgotten in place of the oldest (it holds the
    /// first ones). With each the oldest is not shown again.
    #[tokio::test]
    async fn a_terminal_remembers_only_so_many_requests_as_left_and_shows_a_forgotten_one_again() {
        let most = LEFT_MOST as u64 + 3;
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let view = AsksAtItsSize {
            most,
            asked: 0,
            told: told.clone(),
        };
        let (mut driver, _home, mut app) =
            at_a_view_whose_plugin_presents("tui-left-most", Box::new(view));
        // EVERY ONE BUT THE LAST IS LEFT, a turn at a time: two more than the most.
        app.resize(&mut driver, (101, 24));
        let mut turns = 1;
        while one_is_queued(&app, &driver) && turns < 2 * most {
            steps(&mut app, &mut driver).await;
            turns += 1;
        }
        let held: Vec<String> = app.left.iter().map(|(_, left)| left.clone()).collect();
        let newest: Vec<String> = (most - LEFT_MOST as u64..most)
            .map(|number| format!("r{number}"))
            .collect();
        let remembered = (
            held == newest,
            held.len(),
            held.first().cloned().unwrap_or_default(),
            held.last().cloned().unwrap_or_default(),
        );
        // THE OLDEST IS PRESENTED AGAIN BY ITS PLUGIN: the view asks for it by its name.
        driver.tell_view(1, ASKS, "poke", psio::to_pssz(&("r1".to_string(),)));
        app.settle(&mut driver);
        let shown = app
            .presenting
            .as_ref()
            .map(|(shown, _)| shown.request.as_str());
        assert_eq!(
            (remembered, told.get(), shown),
            (
                (true, LEFT_MOST, "r3".to_string(), format!("r{}", most - 1)),
                most + 1,
                Some("r1")
            )
        );
    }

    /// AN APP'S MOST AT A TERMINAL IS OF WHAT IT HAS QUEUED THERE NOW, AND
    /// ANOTHER APP'S FIRST COMES UP IN ITS TURN. Shop has its most queued
    /// at the terminal (one more was refused) and bank's first is queued
    /// behind. THE TERMINAL'S TURN takes them in their order: bank's, the
    /// last, is the one that is shown, and nothing is queued. WHAT THE
    /// TERMINAL TOOK MADE ROOM: shop's next is queued. It is shown in the
    /// next turn, shop's most is queued behind it, and THE HOME KEY ends
    /// them all: nothing is shown and nothing is queued. WHAT THE HOME
    /// KEY ENDED MADE ROOM: shop's next is queued.
    ///
    /// FAULTS CAUGHT: a most for the terminal, whichever app queued
    /// (bank's is refused, and shop's last is the one that is shown); a
    /// count of what an app ever queued there (shop's next after the
    /// terminal's turn is refused); such a count lowered only by what the
    /// terminal takes in its turn (shop's next after the home key is
    /// refused).
    #[test]
    fn an_apps_most_at_a_terminal_is_of_what_it_has_queued_now_and_another_apps_comes_up_in_its_turn(
    ) {
        use crate::driver::tests::{
            a_decision_is_asked_for, answered, is_queued, queued_at, QUEUED_MOST,
        };
        let (mut driver, shops, _home, mut app, shop, bank) = at_two_views("tui-queued-now");
        let banks = Fake::default();
        assert!(driver.broker.add_plugin("bank", Box::new(banks.clone())));
        driver.settle();
        // (Shop's view asks for `count` decisions more, each of a name of its own: the last one's number.)
        let mut asked = 0;
        let mut shop_asks = |driver: &mut Driver, count: u64| {
            for _ in 0..count {
                asked += 1;
                let request = format!("r{asked}");
                a_decision_is_asked_for(driver, &shops, &shop, 1, "shop", &request, asked);
            }
            asked
        };
        // SHOP AT ITS MOST, one more, and BANK'S FIRST behind.
        shop_asks(&mut driver, QUEUED_MOST + 1);
        a_decision_is_asked_for(&mut driver, &banks, &bank, 1, "bank", "b1", 1);
        // THE TERMINAL'S TURN.
        app.settle(&mut driver);
        assert_eq!(
            (shown(&app).as_deref(), queued_at(&driver, 1).len()),
            (Some("bank b1"), 0)
        );
        // WHAT THE TERMINAL TOOK MADE ROOM.
        let next = shop_asks(&mut driver, 1);
        assert_eq!(
            (queued_at(&driver, 1), answered(&shops, next)),
            (vec![format!("shop r{next}")], is_queued())
        );
        // It is shown, shop's most is queued behind it, and THE HOME KEY ends them all.
        app.settle(&mut driver);
        let first = shop_asks(&mut driver, QUEUED_MOST) - QUEUED_MOST;
        let before = (shown(&app), queued_at(&driver, 1).len() as u64);
        press(&mut app, &mut driver, &["F1"]);
        let after = (shown(&app), queued_at(&driver, 1).len());
        // WHAT THE HOME KEY ENDED MADE ROOM.
        let next = shop_asks(&mut driver, 1);
        assert_eq!(
            (before, after, queued_at(&driver, 1), answered(&shops, next)),
            (
                (Some(format!("shop r{first}")), QUEUED_MOST),
                (None, 0),
                vec![format!("shop r{next}")],
                is_queued()
            )
        );
    }

    // -----------------------------------------------------------------
    // One request that two terminals wait for

    /// alice at TWO terminals of one broker process, each with the views
    /// of `shop` and of the app [`ASKS`] open, `shop` in front. The app's
    /// two views are played ([`Fake`]); its plugin is one that has the
    /// person decide ([`presents_and_refuses`]). A request it is asked
    /// for by its name it names so for every asking: THE BROKER HAS ONE
    /// RECORD FOR IT, whichever terminal's view asked. With the driver:
    /// the home, the two screens, and the app's two views.
    fn at_two_terminals_of_an_app_that_has_the_person_decide(
        name: &str,
    ) -> (Driver, crate::driver::tests::OwnHome, [App; 2], [Fake; 2]) {
        at_two_terminals_of(name, presents_and_refuses(Default::default()))
    }

    /// The same two terminals, with `plugin` as the app's plugin, played.
    fn at_two_terminals_of(
        name: &str,
        plugin: Box<dyn psibase_broker::ModuleIo>,
    ) -> (Driver, crate::driver::tests::OwnHome, [App; 2], [Fake; 2]) {
        let (mut driver, _plugin, home) = a_driver(name, true);
        assert!(driver.broker.add_plugin(ASKS, plugin));
        let views = [Fake::default(), Fake::default()];
        let listed = vec!["shop".to_string(), ASKS.to_string()];
        let apps = [1, 2].map(|seat| {
            driver.attach(seat, None, None, crate::keep::Kept::Nothing, 0);
            driver.open_view(seat, "shop", Box::new(Fake::default()));
            let view = views[seat as usize - 1].clone();
            driver.open_view(seat, ASKS, Box::new(view));
            let (due, size) = (KeyTrial::Due, (100, 24));
            let network = "psibase.test";
            let mut app = App::new(&mut driver, seat, false, listed.clone(), due, network, size);
            app.open = listed.clone();
            app.front = Some("shop".to_string());
            app.settle(&mut driver);
            app
        });
        (driver, home, apps, views)
    }

    /// `seat`'s view of the app asks its plugin for the decision
    /// `request` (the view's asking `number`), with no key of the
    /// person's. The plugin has the app's view presented for it at that
    /// terminal and refuses the asking as the person's to decide first:
    /// the broker keeps the asking while the presentation is open. (No
    /// terminal has a turn here: what is queued stays queued.)
    fn asks_for(driver: &mut Driver, view: &Fake, seat: u64, request: &str, number: u64) {
        let named = psio::to_pssz(&(request.to_string(),));
        view.will_send(ASKS, number, "decide", &named);
        driver.tell_view(seat, ASKS, "poke", vec![]);
        driver.settle();
    }

    /// What a played view's asking `number` was answered: each answer's
    /// kind and its words. (The broker's word that it is held is none.)
    fn answers_to(view: &Fake, number: u64) -> Vec<(String, String)> {
        let answers = view.replies(number).into_iter();
        answers
            .filter(|(kind, _)| kind != psibase_client_plugin::envelope::HELD)
            .map(|(kind, body)| (kind, psio::from_pssz::<String>(&body).unwrap_or_default()))
            .collect()
    }

    /// What a terminal has of the app's requests: what is queued for it
    /// now; and AFTER ITS NEXT TURN, made here, the presentation it
    /// shows, how often its view of the app was told to present, and
    /// where its person is.
    type Has = (Vec<String>, Option<String>, usize, Option<String>);

    fn has_after_its_turn(driver: &mut Driver, app: &mut App, view: &Fake) -> Has {
        let queued = crate::driver::tests::queued_at(driver, app.seat);
        app.settle(driver);
        let told = view.got().into_iter();
        let told = told.filter(|told| told.in_reply_to.is_none() && told.method == "present");
        (queued, shown(app), told.count(), app.front.clone())
    }

    /// NOTHING OF IT: none queued, none shown, the person in `shop` where
    /// they were; and the view was told to present `told` times, before.
    fn nothing_of_it(told: usize) -> Has {
        (Vec::new(), None, told, Some("shop".to_string()))
    }

    /// The presentation of the app's request `r1`, as a case names it.
    fn r1() -> String {
        format!("{ASKS} r1")
    }

    /// A REQUEST THAT TWO TERMINALS SHOW LEAVES BOTH WHERE THE PERSON
    /// LEAVES IT AT ONE. The app's view at each terminal asks for the
    /// decision `r1`, and its plugin names that one request for both
    /// askings: the broker has one record for it, and each terminal
    /// shows the app's view for it. THE HOME KEY AT TERMINAL 1 ends it
    /// undecided: the record is gone, and both askings are answered with
    /// the plugin's refusal. AT TERMINAL 2'S NEXT TURN its view is no
    /// longer shown for a request whose record is gone: nothing is
    /// queued and nothing is shown there, its view is told nothing more,
    /// and its person is where they were, in `shop`.
    ///
    /// FAULTS CAUGHT: a terminal that leaves the presentation it shows
    /// ending it in the broker alone (another terminal goes on showing
    /// the view, for a decision nobody waits for); the other terminals'
    /// screens not told of an end.
    #[test]
    fn a_request_two_terminals_show_leaves_both_where_the_person_leaves_it_at_one() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-shown");
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r1", 1);
        one.settle(&mut driver);
        two.settle(&mut driver);
        let both = (shown(&one), shown(&two));
        // THE HOME KEY AT TERMINAL 1, and terminal 2's next turn.
        press(&mut one, &mut driver, &["F1"]);
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (both, answers_to(&second, 1), there),
            (
                (Some(r1()), Some(r1())),
                vec![refused("r1")],
                nothing_of_it(1)
            )
        );
    }

    /// A REQUEST THE HOME KEY ENDS WHILE IT IS QUEUED LEAVES THE QUEUE OF
    /// ANOTHER TERMINAL TOO. Terminal 1 shows the app's view for `r0`,
    /// and `r1` is queued behind it there. Terminal 2 has `r1` queued
    /// too: its view asked for the same decision, and the broker has one
    /// record for it. THE HOME KEY AT TERMINAL 1 ends both of terminal
    /// 1's, and with `r1` the asking of terminal 2's view is answered.
    /// NOTHING IS QUEUED AT TERMINAL 2 after the key, and at its next
    /// turn its view is not told to present: its person is where they
    /// were, in `shop`.
    ///
    /// FAULTS CAUGHT: the home key ending what is queued in the broker
    /// alone (the request stays in the queue of another terminal and
    /// comes up there, for a decision nobody waits for); the other
    /// terminals' queues not looked at where one ends.
    #[test]
    fn a_request_the_home_key_ends_while_it_is_queued_leaves_the_queue_of_another_terminal_too() {
        use crate::driver::tests::queued_at;
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-queued");
        asks_for(&mut driver, &first, 1, "r0", 1);
        one.settle(&mut driver);
        asks_for(&mut driver, &first, 1, "r1", 2);
        asks_for(&mut driver, &second, 2, "r1", 1);
        let before = (shown(&one), queued_at(&driver, 1), queued_at(&driver, 2));
        // THE HOME KEY AT TERMINAL 1, and terminal 2's next turn.
        press(&mut one, &mut driver, &["F1"]);
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (before, answers_to(&second, 1), there),
            (
                (Some(format!("{ASKS} r0")), vec![r1()], vec![r1()]),
                vec![refused("r1")],
                nothing_of_it(0)
            )
        );
    }

    /// A REQUEST ONE TERMINAL'S PERSON LEFT, ENDED THERE AGAIN WHEN IT
    /// COMES UP AGAIN, LEAVES THE SCREEN OF ANOTHER TERMINAL THAT SHOWS
    /// IT. Terminal 1's person left `r1` (the home key). Terminal 2's
    /// view asks for it, and terminal 2 shows it. Terminal 1's view asks
    /// for it again: at terminal 1 it is one the person left, so its turn
    /// ends it again and shows nothing. The record is gone with that, and
    /// terminal 2's asking is answered: AT TERMINAL 2'S NEXT TURN its
    /// view is no longer shown, and its person is in `shop`.
    ///
    /// FAULT CAUGHT: a terminal ending a request its person left in the
    /// broker alone.
    #[test]
    fn a_request_ended_again_where_its_person_left_it_leaves_the_screen_of_another_terminal() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-left");
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        press(&mut one, &mut driver, &["F1"]);
        // TERMINAL 2 SHOWS IT; terminal 1's view asks for it again.
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        let shows = shown(&two);
        asks_for(&mut driver, &first, 1, "r1", 2);
        one.settle(&mut driver);
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (shows, shown(&one), answers_to(&second, 1), there),
            (Some(r1()), None, vec![refused("r1")], nothing_of_it(1))
        );
    }

    /// A REQUEST ONE TERMINAL CANNOT SHOW LEAVES THE SCREEN OF ANOTHER
    /// TERMINAL THAT SHOWS IT. Terminal 2 shows the app's view for `r1`.
    /// Terminal 1 has the app's view not open and nothing to start it
    /// from; its view (played, under the driver) asks for `r1`, and
    /// terminal 1's turn ends the presentation it cannot show. The record
    /// is gone with that, and terminal 2's asking is answered: AT
    /// TERMINAL 2'S NEXT TURN its view is no longer shown, and its person
    /// is in `shop`.
    ///
    /// FAULT CAUGHT: a terminal ending a presentation it cannot show in
    /// the broker alone.
    #[test]
    fn a_request_one_terminal_cannot_show_leaves_the_screen_of_another_terminal() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-unshown");
        one.open.retain(|open| open != ASKS);
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        let shows = shown(&two);
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        let here = (shown(&one), one.front.clone());
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (shows, here, answers_to(&second, 1), there),
            (
                Some(r1()),
                (None, Some("shop".to_string())),
                vec![refused("r1")],
                nothing_of_it(1)
            )
        );
    }

    /// A REQUEST QUEUED FOR A TERMINAL THAT LEAVES LEAVES THE SCREEN OF
    /// ANOTHER TERMINAL THAT SHOWS IT. Terminal 2 shows the app's view
    /// for `r1`; terminal 1's view asked for it too, and it is queued
    /// there. TERMINAL 1 LEAVES (the broker process goes on without it):
    /// what was queued for it is ended. The record is gone with that, and
    /// terminal 2's asking is answered: AT TERMINAL 2'S NEXT TURN its
    /// view is no longer shown, and its person is in `shop`.
    ///
    /// FAULT CAUGHT: what is queued for a terminal that leaves ended in
    /// the broker alone.
    #[test]
    fn a_request_queued_for_a_terminal_that_leaves_leaves_the_screen_of_another_terminal() {
        use crate::driver::tests::queued_at;
        let (mut driver, _home, [one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-gone");
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        asks_for(&mut driver, &first, 1, "r1", 1);
        let before = (shown(&two), queued_at(&driver, 1));
        // TERMINAL 1 LEAVES.
        one.leave(&mut driver);
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (before, answers_to(&second, 1), there),
            (
                (Some(r1()), vec![r1()]),
                vec![refused("r1")],
                nothing_of_it(1)
            )
        );
    }

    /// A REQUEST THAT IS REFUSED FOR ONE TERMINAL LEAVES THE SCREEN OF
    /// ANOTHER TERMINAL THAT SHOWS IT. Terminal 2 shows the app's view
    /// for `r1`. Terminal 1 is one that shows no view for a decision (as
    /// a command's is); its view asks for `r1`, and the plugin's
    /// `present` is refused: nobody is there to be shown it. The request
    /// is ended undecided with that refusal: the record is gone, and both
    /// askings are answered. AT TERMINAL 2'S NEXT TURN its view is no
    /// longer shown, and its person is in `shop`. AND NOTHING OF IT IS
    /// KEPT FOR THE TERMINAL THAT SHOWS NO VIEW: it has no turn that
    /// would take it.
    ///
    /// FAULTS CAUGHT: the refusal of a `present` ending the request in
    /// the broker alone; an end told to a terminal that shows no view
    /// (its list grows for as long as it is there).
    #[test]
    fn a_request_refused_for_one_terminal_leaves_the_screen_of_another_terminal() {
        let (mut driver, _home, [_one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-refused");
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        let shows = shown(&two);
        driver.terminal(1).can_present = false;
        asks_for(&mut driver, &first, 1, "r1", 1);
        let both = (answers_to(&first, 1), answers_to(&second, 1));
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (shows, both, there, driver.term(1).dismissed.len()),
            (
                Some(r1()),
                (vec![refused("r1")], vec![refused("r1")]),
                nothing_of_it(1),
                0
            )
        );
    }

    /// A REQUEST THAT IS PRESENTED ANEW FOR A TERMINAL BEFORE ITS TURN
    /// STAYS ON ITS SCREEN. Both terminals show the app's view for `r1`,
    /// and THE HOME KEY AT TERMINAL 1 ends it: terminal 2's asking is
    /// answered. BEFORE TERMINAL 2 HAS ITS TURN its view asks for `r1`
    /// again (as a view does that asks again when it is refused), and
    /// the plugin has the view presented for it anew: a record is open
    /// again, and the second asking waits for it. AT TERMINAL 2'S TURN
    /// the view it shows stays: it stands for the request that is open
    /// now, and the end that came before is no end of that one.
    ///
    /// FAULT CAUGHT: an end kept for a terminal past the moment the same
    /// request is presented for it anew (its turn passes over the queued
    /// one, which it shows already, and then leaves the view: the new
    /// asking waits with nothing shown).
    #[test]
    fn a_request_presented_anew_for_a_terminal_before_its_turn_stays_on_its_screen() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-one-request-anew");
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r1", 1);
        one.settle(&mut driver);
        two.settle(&mut driver);
        // THE HOME KEY AT TERMINAL 1; terminal 2's view asks again before terminal 2's turn.
        press(&mut one, &mut driver, &["F1"]);
        asks_for(&mut driver, &second, 2, "r1", 2);
        two.settle(&mut driver);
        let (ended, waits) = (answers_to(&second, 1), answers_to(&second, 2));
        assert_eq!(
            (ended, shown(&two), two.front.as_deref(), waits),
            (vec![refused("r1")], Some(r1()), Some(ASKS), Vec::new())
        );
    }

    // -----------------------------------------------------------------
    // What a plugin ends, and what is kept of it for a terminal

    /// THE APP'S PLUGIN AS ONE THAT ALSO ENDS WHAT IT HAD PRESENTED,
    /// played. Asked `decide` with a name it does as
    /// [`presents_and_refuses`]: the view presented for that request
    /// while it serves the asking, and the asking refused as the
    /// person's to decide first once the host took the presentation in.
    /// Asked `nobody` with a name it has the view presented for that
    /// request OF ITS OWN ACCORD (it serves no asking with that call: a
    /// `present` nobody is there for). Asked `done` with a name it says
    /// that the decision is made (`dismiss`); an asking for that request
    /// that is delivered to it once more is answered then, and that
    /// decision is used up with it: asked `decide` with the name again,
    /// it has the view presented anew.
    fn presents_and_ends() -> Box<dyn psibase_broker::ModuleIo> {
        use crate::driver::tests::{to_the_host, Acting};
        use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
        let mut calls = 0u64;
        let mut open = std::collections::HashMap::<u64, (u64, String)>::new();
        let mut decided = std::collections::HashSet::new();
        Box::new(Acting::of(move |instance, heard: &Envelope| {
            let reply = |to: u64, method: &str, body: Vec<u8>| Envelope {
                instance,
                in_reply_to: Some(to),
                method: method.to_string(),
                body,
                ..Envelope::default()
            };
            if let Some(call) = heard.in_reply_to {
                let Some((asking, request)) = open.remove(&call) else {
                    return vec![];
                };
                let refusal = psibase_client_plugin::Error::needs_user(ASKS, &request, "decide");
                return vec![reply(asking, ERROR, psio::to_pssz(&refusal.to_string()))];
            }
            let Ok((request,)) = psio::from_pssz::<(String,)>(&heard.body) else {
                return vec![];
            };
            calls += 1;
            let present = psio::to_pssz(&("decide".to_string(), request.clone()));
            match heard.method.as_str() {
                "decide" if decided.remove(&request) => vec![reply(heard.request, OK, vec![])],
                "decide" => {
                    open.insert(calls, (heard.request, request));
                    let serving = Some(heard.request);
                    vec![to_the_host(instance, serving, calls, "present", present)]
                }
                "nobody" => vec![
                    reply(heard.request, OK, vec![]),
                    to_the_host(instance, None, calls, "present", present),
                ],
                "done" => {
                    let said = psio::to_pssz(&(request.clone(),));
                    decided.insert(request);
                    vec![
                        reply(heard.request, OK, vec![]),
                        to_the_host(instance, None, calls, "dismiss", said),
                    ]
                }
                _ => vec![],
            }
        }))
    }

    /// `seat`'s view of the app has its plugin do `what` with the
    /// request `request` (the view's asking `number`; [`presents_and_ends`]
    /// says what), with no key of the person's. No terminal has a turn
    /// here.
    fn has_its_plugin(
        driver: &mut Driver,
        view: &Fake,
        seat: u64,
        what: &str,
        request: &str,
        number: u64,
    ) {
        view.will_send(ASKS, number, what, &psio::to_pssz(&(request.to_string(),)));
        driver.tell_view(seat, ASKS, "poke", vec![]);
        driver.settle();
    }

    /// What waits at the terminal `seat` for its next turn, and what is
    /// kept for it: how many presentations are queued for it, how many
    /// requests it holds, and how many ends it is told of.
    fn waits_at(driver: &Driver, seat: u64) -> (usize, usize, usize) {
        let (held, ends) = crate::driver::tests::kept_at(driver, seat);
        (driver.term(seat).presentations.len(), held, ends)
    }

    /// REQUESTS THAT ARE PRESENTED FOR A TERMINAL AND END BEFORE ITS TURN
    /// LEAVE IT NOTHING TO ACT ON. The terminal shows the app's view for
    /// `r0`. BETWEEN TWO OF ITS TURNS the app's plugin has the view
    /// presented for a hundred requests of other names, one after
    /// another, and ends each at once by presenting it for nobody (that
    /// ends a request undecided for every terminal: the plugin does it
    /// with no terminal's doing). Each asking that waited is answered
    /// with the plugin's refusal as it was. AND NOTHING WAITS FOR THE
    /// TERMINAL: none is queued, and it is told of no end, because its
    /// turn took none of them; the one request it holds is `r0`. At its
    /// turn it shows `r0` as before, and its view was told to present
    /// once.
    ///
    /// FAULTS CAUGHT: every terminal that shows views told of every end
    /// (a hundred entries); an end kept for a request that was only
    /// queued for the terminal.
    #[test]
    fn requests_presented_for_a_terminal_and_ended_before_its_turn_leave_it_nothing_to_act_on() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-ended-queued", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r0", 1);
        one.settle(&mut driver);
        for number in 1..=100u64 {
            let request = format!("n{number}");
            asks_for(&mut driver, &first, 1, &request, 2 * number);
            has_its_plugin(&mut driver, &first, 1, "nobody", &request, 2 * number + 1);
        }
        let (waits, answered) = (waits_at(&driver, 1), answers_to(&first, 2));
        let has = has_after_its_turn(&mut driver, &mut one, &first);
        let shows_r0 = (
            Vec::new(),
            Some(format!("{ASKS} r0")),
            1,
            Some(ASKS.to_string()),
        );
        assert_eq!(
            (waits, answered, has),
            ((0, 1, 0), vec![refused("n1")], shows_r0)
        );
    }

    /// THE SAME WHERE THE PLUGIN SAYS THAT EACH DECISION IS MADE: the
    /// same rule, the same count. The terminal shows the app's view for
    /// `r0`; between two of its turns the plugin has the view presented
    /// for a hundred requests of other names and says of each at once
    /// that it is decided (`dismiss`). Each asking is delivered to the
    /// plugin once more and answered. None of them is queued for the
    /// terminal any more and it is told of no end; at its turn it shows
    /// `r0` as before, and its view was told to present once.
    ///
    /// FAULTS CAUGHT: a decided request left queued for the terminal (it
    /// comes up at the terminal's turn, and the app's most stops the
    /// sixty-fifth); every terminal told of every decision.
    #[test]
    fn requests_presented_for_a_terminal_and_decided_before_its_turn_leave_it_nothing_to_act_on() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-decided-before", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r0", 1);
        one.settle(&mut driver);
        for number in 1..=100u64 {
            let request = format!("n{number}");
            asks_for(&mut driver, &first, 1, &request, 2 * number);
            has_its_plugin(&mut driver, &first, 1, "done", &request, 2 * number + 1);
        }
        let (waits, answered) = (waits_at(&driver, 1), answers_to(&first, 200));
        let has = has_after_its_turn(&mut driver, &mut one, &first);
        let shows_r0 = (
            Vec::new(),
            Some(format!("{ASKS} r0")),
            1,
            Some(ASKS.to_string()),
        );
        let ok = psibase_client_plugin::envelope::OK.to_string();
        assert_eq!(
            (waits, answered, has),
            ((0, 1, 0), vec![(ok, String::new())], shows_r0)
        );
    }

    /// A REQUEST THAT IS PRESENTED FOR NOBODY IS TOLD TO NO TERMINAL. The
    /// app's plugin has its view presented for a request while it serves
    /// no asking of a view: nobody is there to be shown it, and the
    /// request is ended undecided. No terminal's turn took it, so no
    /// terminal is told that it ended, and none holds it.
    ///
    /// FAULT CAUGHT: every terminal that shows views told of every end.
    #[test]
    fn a_request_presented_for_nobody_is_told_to_no_terminal() {
        let (mut driver, _home, _terminals, [first, _second]) =
            at_two_terminals_of("tui-nobodys", presents_and_ends());
        has_its_plugin(&mut driver, &first, 1, "nobody", "x1", 1);
        assert_eq!(
            (waits_at(&driver, 1), waits_at(&driver, 2)),
            ((0, 0, 0), (0, 0, 0))
        );
    }

    /// A REQUEST WHOSE DECISION IS MADE WHILE IT IS QUEUED NEVER COMES
    /// UP, AND THE ONE THAT IS SHOWN STAYS. The terminal shows the app's
    /// view for `r1`; `r2` is queued behind it, and the plugin says that
    /// `r2` is decided before the terminal's turn. AT THAT TURN nothing
    /// is queued, the view is not told to present again, the person is
    /// still in the app's view for `r1`, and the asking for `r1` waits
    /// on: nobody ended it. (Brought up, a request that is over took the
    /// place of the one the person was deciding, which was ended
    /// undecided for it.)
    ///
    /// FAULT CAUGHT: a decided request left queued (it comes up: `r1` is
    /// ended undecided, and the person is in the app's view for `r2`, a
    /// decision that is made).
    #[test]
    fn a_request_decided_while_it_is_queued_never_comes_up_and_the_one_shown_stays() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-decided-queued", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        asks_for(&mut driver, &first, 1, "r2", 2);
        has_its_plugin(&mut driver, &first, 1, "done", "r2", 3);
        let has = has_after_its_turn(&mut driver, &mut one, &first);
        let shows_r1 = (Vec::new(), Some(r1()), 1, Some(ASKS.to_string()));
        assert_eq!((has, answers_to(&first, 1)), (shows_r1, Vec::new()));
    }

    /// A REQUEST THAT ENDS AFTER THE TERMINAL'S TURN TOOK IT AND BEFORE
    /// IT IS SHOWN IS PASSED OVER, AND THE ONE AFTER IT IS SHOWN. Four
    /// are queued: `r1` to `r4`. The turn takes all four; as the app's
    /// view is brought to the front for `r1` it has its plugin say that
    /// `r3` is decided, in a burst the turn carries there. `r3` is
    /// neither queued nor shown at that moment: the turn holds it. The
    /// turn shows `r1`, then `r2` (bringing a view to the front settles
    /// once more, inside the turn), PASSES OVER `r3` and shows `r4`: the
    /// view was told to present three times, and the person is in the
    /// app's view for `r4`.
    ///
    /// FAULTS CAUGHT: the turn not looking at the ends it was told of
    /// before it shows one (`r3` is shown after its end: the view is
    /// told to present four times); the settle inside the turn taking
    /// the ends off the list (that of `r3` is gone when the turn comes
    /// to it).
    #[test]
    fn a_request_that_ends_after_the_turn_took_it_and_before_it_is_shown_is_passed_over() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-ended-taken", presents_and_ends());
        for (number, request) in [(1, "r1"), (2, "r2"), (3, "r3"), (4, "r4")] {
            asks_for(&mut driver, &first, 1, request, number);
        }
        // (Sent with what the view is told next: it is brought to the front for `r1`.)
        first.will_send(ASKS, 5, "done", &psio::to_pssz(&("r3".to_string(),)));
        let has = has_after_its_turn(&mut driver, &mut one, &first);
        let queued = ["r1", "r2", "r3", "r4"].map(|request| format!("{ASKS} {request}"));
        let shows_r4 = Some(format!("{ASKS} r4"));
        assert_eq!(has, (queued.to_vec(), shows_r4, 3, Some(ASKS.to_string())));
    }

    /// A REQUEST PRESENTED ANEW WHILE ITS END WAITS IS HELD AGAIN, AND
    /// ITS NEXT END IS ACTED ON. Both terminals show the app's view for
    /// `r1`; the home key at terminal 1 ends it, and terminal 2 is told.
    /// BEFORE TERMINAL 2'S TURN its view asks for `r1` again and the
    /// plugin has the view presented anew (the end that waited is an end
    /// of the record before: it is told no more); AND THEN THE REQUEST
    /// ENDS AGAIN, still before that turn (the plugin presents it for
    /// nobody). The second asking is answered with the plugin's refusal,
    /// and AT TERMINAL 2'S TURN the view is no longer shown: its person
    /// is in `shop`.
    ///
    /// FAULT CAUGHT: the end that waited dropped where the request is
    /// presented anew, and the terminal no longer known to hold the
    /// request (its next end is told to nobody: terminal 2 goes on
    /// showing the view of a request that is over).
    #[test]
    fn a_request_presented_anew_while_its_end_waits_is_held_again_and_its_next_end_is_acted_on() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of("tui-anew-ended", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r1", 1);
        one.settle(&mut driver);
        two.settle(&mut driver);
        press(&mut one, &mut driver, &["F1"]);
        asks_for(&mut driver, &second, 2, "r1", 2);
        has_its_plugin(&mut driver, &second, 2, "nobody", "r1", 3);
        let there = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (answers_to(&second, 2), there),
            (vec![refused("r1")], nothing_of_it(1))
        );
    }

    /// A REQUEST THAT IS ENDED MANY TIMES IS TOLD ONCE TO THE TERMINAL
    /// THAT SHOWS IT, AND THAT TERMINAL LEAVES THE VIEW. The terminal
    /// shows the app's view for `r1`. Between two of its turns the
    /// plugin says fifty times that `r1` is decided, and presents it
    /// for nobody as often. ONE END WAITS FOR THE TERMINAL, which holds
    /// the request no more; at its turn the view is no longer shown and
    /// its person is in `shop`.
    ///
    /// FAULTS CAUGHT: an end kept each time it is said (a hundred
    /// entries); no end kept for a request the terminal shows (the view
    /// stays, for a decision that is made).
    #[test]
    fn a_request_ended_many_times_is_told_once_to_the_terminal_that_shows_it() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-ended-often", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        for number in 1..=50u64 {
            has_its_plugin(&mut driver, &first, 1, "done", "r1", 2 * number);
            has_its_plugin(&mut driver, &first, 1, "nobody", "r1", 2 * number + 1);
        }
        let waits = waits_at(&driver, 1);
        let has = has_after_its_turn(&mut driver, &mut one, &first);
        assert_eq!((waits, has), ((0, 0, 1), nothing_of_it(1)));
    }

    /// BETWEEN TWO TURNS A TERMINAL IS KEPT THE ONE REQUEST IT SHOWS (it
    /// holds that one, or one end of it waits), AND BESIDE IT ONLY WHAT
    /// IS QUEUED FOR IT, or one end of such a one. On the road walked
    /// here nothing is beside it (the next case walks one where
    /// something is). Read after each step here: how many
    /// presentations are queued for the terminal, how many requests it
    /// holds, how many ends wait for it.
    /// - ITS TURN TOOK THREE (`r1` to `r3`; each was shown in its turn,
    ///   and the terminal ended the two before `r3` itself): it holds
    ///   `r3`, and no end waits.
    /// - `r3` ENDS (its plugin presents it for nobody): it is held no
    ///   more, and its end waits.
    /// - `r3` IS PRESENTED ANEW before the terminal's turn: it is queued
    ///   and held again, and no end waits.
    /// - THE TERMINAL'S TURN: it shows `r3` as before.
    /// - ITS PERSON LEAVES THE VIEW (the view says it is done): the
    ///   terminal ended the request itself. Nothing is kept.
    ///
    /// FAULTS CAUGHT: what a turn takes not noted (the terminal holds
    /// nothing, and is told of no end); a request left among those held
    /// when it ends; the end that waited dropped where the request is
    /// presented anew, and the request not held again; an end the
    /// terminal made itself left on its own list.
    #[test]
    fn between_two_turns_a_terminal_is_kept_the_one_request_it_shows() {
        use psibase_client_plugin::envelope::HOST;
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-kept-count", presents_and_ends());
        for (number, request) in [(1, "r1"), (2, "r2"), (3, "r3")] {
            asks_for(&mut driver, &first, 1, request, number);
        }
        one.settle(&mut driver);
        let took_three = waits_at(&driver, 1);
        has_its_plugin(&mut driver, &first, 1, "nobody", "r3", 4);
        let ended = waits_at(&driver, 1);
        asks_for(&mut driver, &first, 1, "r3", 5);
        let anew = waits_at(&driver, 1);
        one.settle(&mut driver);
        let (after, shows) = (waits_at(&driver, 1), shown(&one));
        first.will_send(HOST, 0, "quit", &[]);
        driver.tell_view(1, ASKS, "poke", vec![]);
        one.settle(&mut driver);
        let left = (waits_at(&driver, 1), shown(&one));
        assert_eq!(
            (took_three, ended, anew, (after, shows), left),
            (
                (0, 1, 0),
                (0, 0, 1),
                (1, 1, 0),
                ((0, 1, 0), Some(format!("{ASKS} r3"))),
                ((0, 0, 0), None)
            )
        );
    }

    /// A REQUEST THAT IS HELD AGAIN BESIDE THE ONE THAT IS SHOWN IS
    /// QUEUED FOR THE TERMINAL, AND ITS NEXT TURN TAKES IT LIKE ANY
    /// OTHER. The terminal shows the app's view for `r1`, and `r1` is
    /// over (its plugin presents it for nobody): its end waits. `r2` is
    /// queued. THE TERMINAL'S TURN takes `r2`, which takes the place of
    /// `r1`: the end is looked at, and stays. As the view is brought to
    /// the front for `r2` it asks for `r1` again, and its plugin has it
    /// presented anew for this terminal, in a burst that turn carries:
    /// the end that waited is taken, `r1` is held again, and it is
    /// queued. AFTER THAT TURN `r2` is shown; the terminal holds two
    /// requests, `r2` and `r1`, though no turn has taken `r1` since;
    /// AND `r1` IS QUEUED FOR IT. No end waits. AFTER THE NEXT TURN
    /// `r1` is shown, and the terminal holds that one: nothing is
    /// queued, and no end waits.
    ///
    /// FAULT CAUGHT: a `present` that holds a request again and does
    /// not queue it (the terminal holds, beside the one it shows, a
    /// request no turn of its takes: it is never shown, and its asking
    /// waits on).
    #[test]
    fn a_request_held_again_beside_the_one_shown_is_queued_for_the_terminal() {
        use crate::driver::tests::queued_at;
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-kept-beside", presents_and_ends());
        // THE TERMINAL SHOWS `r1`; `r1` IS OVER; `r2` is queued.
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        has_its_plugin(&mut driver, &first, 1, "nobody", "r1", 2);
        asks_for(&mut driver, &first, 1, "r2", 3);
        let before = (shown(&one), waits_at(&driver, 1));
        // (Sent with what the view is told next, in the turn: `r1` anew.)
        first.will_send(ASKS, 4, "decide", &psio::to_pssz(&("r1".to_string(),)));
        one.settle(&mut driver);
        let turn = (shown(&one), queued_at(&driver, 1), waits_at(&driver, 1));
        one.settle(&mut driver);
        let next = (shown(&one), waits_at(&driver, 1));
        let r2 = format!("{ASKS} r2");
        assert_eq!(
            (before, turn, next),
            (
                (Some(r1()), (1, 0, 1)),
                (Some(r2), vec![r1()], (1, 2, 0)),
                (Some(r1()), (0, 1, 0))
            )
        );
    }

    // -----------------------------------------------------------------
    // A request that is over while a terminal still shows its view

    /// A REQUEST WHOSE DECISION IS MADE AS ANOTHER IS PRESENTED IS NOT
    /// ONE ITS PERSON LEFT. The terminal shows the app's view for `r1`.
    /// IN ONE BURST the app's plugin says that `r1` is decided and has
    /// the view presented for `r2`. AT THE TERMINAL'S TURN `r2` is shown
    /// in its place, and `r1` is over: nobody left it. Then `r2` is
    /// decided too, and the person is back where they were before
    /// either, in `shop`. THEN `r1` IS PRESENTED ANEW (another decision
    /// of that name): it is shown as any other, and its asking waits
    /// for the person.
    ///
    /// FAULTS CAUGHT: a request that is over put among those the person
    /// left where another takes its place (presented anew it is ended at
    /// once and never shown); the view of a request that is over not
    /// given up for where the person was (after `r2` they are in the
    /// app's view, where nothing is to decide).
    #[test]
    fn a_request_decided_as_another_is_presented_is_not_one_its_person_left() {
        let (mut driver, _home, [mut one, _two], [first, _second]) =
            at_two_terminals_of("tui-over-decided", presents_and_ends());
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        // ONE BURST: `r1` is decided, and `r2` is presented.
        first.will_send(ASKS, 2, "done", &psio::to_pssz(&("r1".to_string(),)));
        asks_for(&mut driver, &first, 1, "r2", 3);
        one.settle(&mut driver);
        let next = shown(&one);
        has_its_plugin(&mut driver, &first, 1, "done", "r2", 4);
        one.settle(&mut driver);
        let back = (shown(&one), one.front.clone());
        // `r1` ANEW.
        asks_for(&mut driver, &first, 1, "r1", 5);
        let anew = has_after_its_turn(&mut driver, &mut one, &first);
        assert_eq!(
            (next, back, anew, answers_to(&first, 5)),
            (
                Some(format!("{ASKS} r2")),
                (None, Some("shop".to_string())),
                (vec![r1()], Some(r1()), 3, Some(ASKS.to_string())),
                Vec::new()
            )
        );
    }

    /// A REQUEST THAT ENDED AT ANOTHER TERMINAL AS ANOTHER IS PRESENTED
    /// HERE IS NOT ONE THIS TERMINAL'S PERSON LEFT. Both terminals show
    /// the app's view for `r1`. THE HOME KEY AT TERMINAL 1 ends it; and
    /// before terminal 2's turn its view asks for `r2`, which is queued
    /// for terminal 2. AT TERMINAL 2'S TURN `r2` is shown in its place;
    /// its person touched nothing, and left nothing. THEN `r1` IS
    /// PRESENTED ANEW FOR TERMINAL 2: it is shown, and its asking waits.
    ///
    /// FAULT CAUGHT: a request another terminal ended put among those
    /// this terminal's person left (presented anew it is ended at once).
    #[test]
    fn a_request_ended_at_another_terminal_as_another_is_presented_here_is_not_one_left_here() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-over-elsewhere");
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r1", 1);
        one.settle(&mut driver);
        two.settle(&mut driver);
        // THE HOME KEY AT TERMINAL 1; `r2` is presented for terminal 2 before its turn.
        press(&mut one, &mut driver, &["F1"]);
        asks_for(&mut driver, &second, 2, "r2", 2);
        two.settle(&mut driver);
        let next = shown(&two);
        // `r1` ANEW, for terminal 2.
        asks_for(&mut driver, &second, 2, "r1", 3);
        let anew = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (next, anew, answers_to(&second, 3)),
            (
                Some(format!("{ASKS} r2")),
                (vec![r1()], Some(r1()), 3, Some(ASKS.to_string())),
                Vec::new()
            )
        );
    }

    /// THE APP'S VIEW AS ONE WHOSE PERSON DECIDES ONE REQUEST AT ONCE,
    /// played. Poked with a request's name it asks its plugin for that
    /// decision (`decide`). TOLD TO PRESENT the request `decides`, it has
    /// its plugin say that this decision is made (`done`), in the burst
    /// in which it is told; once: presented for that name again it does
    /// nothing. `told` counts how often it was told to present.
    struct DecidesWhenTold {
        decides: Option<String>,
        asked: u64,
        told: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl psibase_broker::ModuleIo for DecidesWhenTold {
        fn deliver(
            &mut self,
            envelope: &psibase_client_plugin::envelope::Envelope,
        ) -> Result<Vec<psibase_client_plugin::envelope::Envelope>> {
            let (method, body) = match (envelope.in_reply_to, envelope.method.as_str()) {
                (None, "poke") => ("decide", envelope.body.clone()),
                (None, "present") => {
                    self.told.set(self.told.get() + 1);
                    let named = psio::from_pssz::<(String, String)>(&envelope.body).ok();
                    let request = named.map(|(_, request)| request).unwrap_or_default();
                    if self.decides.as_deref() != Some(request.as_str()) {
                        return Ok(vec![]);
                    }
                    self.decides = None;
                    ("done", psio::to_pssz(&(request,)))
                }
                _ => return Ok(vec![]),
            };
            self.asked += 1;
            Ok(vec![psibase_client_plugin::envelope::Envelope {
                instance: envelope.instance,
                request: self.asked,
                to: ASKS.to_string(),
                method: method.to_string(),
                body,
                ..Default::default()
            }])
        }
    }

    /// THE SAME INSIDE ONE TURN: A REQUEST DECIDED AFTER THE TURN SHOWED
    /// IT, WHILE THE TURN GOES ON TO THE NEXT, IS NOT ONE ITS PERSON
    /// LEFT. `r1` and `r2` are queued for the terminal, and its turn
    /// takes both. It shows `r1`; told to present it, the view has its
    /// plugin say that `r1` is decided, in the burst the turn carries
    /// there. The turn goes on to `r2` and shows it in `r1`'s place: the
    /// view was told to present twice. THEN `r1` IS PRESENTED ANEW: it
    /// is shown as any other (the view is told a third time).
    ///
    /// FAULT CAUGHT: a request that is over put among those the person
    /// left where the same turn goes on to the next one.
    #[test]
    fn a_request_decided_in_the_turn_that_showed_it_is_not_one_its_person_left() {
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let view = DecidesWhenTold {
            decides: Some("r1".to_string()),
            asked: 0,
            told: told.clone(),
        };
        let (mut driver, _home, mut app) =
            at_a_view_and_its_plugin("tui-over-in-turn", Box::new(view), presents_and_ends());
        let poke = |driver: &mut Driver, request: &str| {
            driver.tell_view(1, ASKS, "poke", psio::to_pssz(&(request.to_string(),)));
            driver.settle();
        };
        poke(&mut driver, "r1");
        poke(&mut driver, "r2");
        let queued = crate::driver::tests::queued_at(&driver, 1);
        app.settle(&mut driver);
        let turn = (shown(&app), told.get());
        // `r1` ANEW.
        poke(&mut driver, "r1");
        app.settle(&mut driver);
        assert_eq!(
            (queued, turn, shown(&app), told.get()),
            (
                vec![r1(), format!("{ASKS} r2")],
                (Some(format!("{ASKS} r2")), 2),
                Some(r1()),
                3
            )
        );
    }

    /// A REQUEST THAT IS OVER IS NOT ENDED ONCE MORE BY A TERMINAL THAT
    /// STILL SHOWS ITS VIEW. Terminal 2 shows the app's view for `r1`,
    /// and `r1` ends (its plugin presents it for nobody): the end waits
    /// for terminal 2, which shows the view still. BEFORE TERMINAL 2'S
    /// TURN terminal 1's view asks for `r1`: the plugin has the view
    /// presented anew, for terminal 1, and the broker has a new record
    /// for it. And `r2` is presented for terminal 2. AT TERMINAL 2'S
    /// TURN `r2` takes the place of the view it showed. THE NEW `r1` IS
    /// NOT ENDED BY THAT: terminal 1's asking waits on, `r1` is queued
    /// for terminal 1 as before, and at terminal 1's turn it is shown.
    ///
    /// FAULT CAUGHT: a request that is over ended once more where
    /// another takes its place (the one door then ends the record that
    /// is open now: another terminal loses a request over a view this
    /// one only still showed).
    #[test]
    fn a_request_that_is_over_is_not_ended_once_more_where_another_takes_its_place() {
        use crate::driver::tests::queued_at;
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of("tui-over-not-ended", presents_and_ends());
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        has_its_plugin(&mut driver, &second, 2, "nobody", "r1", 2);
        let stale = (shown(&two), waits_at(&driver, 2));
        // `r1` ANEW FOR TERMINAL 1, and `r2` for terminal 2; then terminal 2's turn.
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r2", 3);
        two.settle(&mut driver);
        let there = (shown(&two), answers_to(&first, 1), queued_at(&driver, 1));
        one.settle(&mut driver);
        assert_eq!(
            (stale, there, shown(&one)),
            (
                (Some(r1()), (0, 0, 1)),
                (Some(format!("{ASKS} r2")), Vec::new(), vec![r1()]),
                Some(r1())
            )
        );
    }

    /// THE HOME KEY AT A TERMINAL THAT STILL SHOWS A REQUEST THAT IS OVER
    /// LEAVES THE VIEW, AND NOTHING MORE. Both terminals show the app's
    /// view for `r1`; the home key at terminal 1 ends it. BEFORE
    /// TERMINAL 2 HAS ITS TURN its person presses the home key too: the
    /// view is left and they are in `shop`. The request was over
    /// already: this person left nothing. PRESENTED ANEW FOR TERMINAL 2,
    /// `r1` is shown, and its asking waits.
    ///
    /// FAULT CAUGHT: a request that is over put among those the person
    /// left where the home key comes to it first.
    #[test]
    fn the_home_key_at_a_request_that_is_over_leaves_its_view_and_nothing_more() {
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of_an_app_that_has_the_person_decide("tui-over-home-key");
        asks_for(&mut driver, &first, 1, "r1", 1);
        asks_for(&mut driver, &second, 2, "r1", 1);
        one.settle(&mut driver);
        two.settle(&mut driver);
        // THE HOME KEY AT TERMINAL 1, and then at terminal 2, which had no turn in between.
        press(&mut one, &mut driver, &["F1"]);
        press(&mut two, &mut driver, &["F1"]);
        let out = (shown(&two), two.front.clone());
        // `r1` ANEW, for terminal 2.
        asks_for(&mut driver, &second, 2, "r1", 2);
        let anew = has_after_its_turn(&mut driver, &mut two, &second);
        assert_eq!(
            (out, anew, answers_to(&second, 2)),
            (
                (None, Some("shop".to_string())),
                (vec![r1()], Some(r1()), 2, Some(ASKS.to_string())),
                Vec::new()
            )
        );
    }

    /// A TERMINAL THAT LEAVES WHILE IT STILL SHOWS A REQUEST THAT IS OVER
    /// ENDS NOTHING WITH IT. Terminal 2 shows the app's view for `r1`,
    /// and `r1` ends (its plugin presents it for nobody). Terminal 1's
    /// view asks for `r1`: presented anew, for terminal 1. TERMINAL 2
    /// LEAVES before it had a turn. The new `r1` is not ended by that:
    /// terminal 1's asking waits on, and at its turn terminal 1 shows
    /// the view for it.
    ///
    /// FAULT CAUGHT: a request that is over ended once more where the
    /// terminal that still showed its view leaves.
    #[test]
    fn a_terminal_that_leaves_at_a_request_that_is_over_ends_nothing_with_it() {
        use crate::driver::tests::queued_at;
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of("tui-over-leaves", presents_and_ends());
        asks_for(&mut driver, &second, 2, "r1", 1);
        two.settle(&mut driver);
        has_its_plugin(&mut driver, &second, 2, "nobody", "r1", 2);
        asks_for(&mut driver, &first, 1, "r1", 1);
        // TERMINAL 2 LEAVES.
        two.leave(&mut driver);
        let waits = (answers_to(&first, 1), queued_at(&driver, 1));
        one.settle(&mut driver);
        assert_eq!((waits, shown(&one)), ((Vec::new(), vec![r1()]), Some(r1())));
    }

    /// THE APP'S VIEW AS ONE THAT HAS A REQUEST ENDED WHERE AN ASKING OF
    /// ITS OWN IS ANSWERED, played. Poked with what its plugin is to do
    /// and a request's name, it asks its plugin for that
    /// ([`presents_and_ends`] says what each is). WHEN ITS ASKING OF THE
    /// NUMBER IN `when` IS ANSWERED it has its plugin present the
    /// request named there for nobody, in the burst that carries the
    /// answer: that request ends there, undecided. Once. `told` counts
    /// how often it was told to present; what its askings were answered
    /// it keeps (`answered`: the asking's number, then the answer's kind
    /// and its words).
    struct EndsAnotherWhenAnswered {
        when: Option<(u64, String)>,
        asked: u64,
        told: std::rc::Rc<std::cell::Cell<u64>>,
        answered: AnsweredByNumber,
    }

    /// What a played view's askings were answered, each with the number
    /// of its asking.
    type AnsweredByNumber = std::rc::Rc<std::cell::RefCell<Vec<(u64, (String, String))>>>;

    impl psibase_broker::ModuleIo for EndsAnotherWhenAnswered {
        fn deliver(
            &mut self,
            envelope: &psibase_client_plugin::envelope::Envelope,
        ) -> Result<Vec<psibase_client_plugin::envelope::Envelope>> {
            let (method, request) = match (envelope.in_reply_to, envelope.method.as_str()) {
                (None, "poke") => match psio::from_pssz::<(String, String)>(&envelope.body) {
                    Ok(asked) => asked,
                    Err(_) => return Ok(vec![]),
                },
                (None, "present") => {
                    self.told.set(self.told.get() + 1);
                    return Ok(vec![]);
                }
                // (The broker's word that an asking is held for the person
                // is no answer to it.)
                (Some(_), psibase_client_plugin::envelope::HELD) => return Ok(vec![]),
                (Some(asking), kind) => {
                    let words = psio::from_pssz::<String>(&envelope.body).unwrap_or_default();
                    let said = (kind.to_string(), words);
                    self.answered.borrow_mut().push((asking, said));
                    if !matches!(&self.when, Some((at, _)) if *at == asking) {
                        return Ok(vec![]);
                    }
                    let ends = self.when.take().map(|(_, ends)| ends);
                    ("nobody".to_string(), ends.unwrap_or_default())
                }
                _ => return Ok(vec![]),
            };
            self.asked += 1;
            Ok(vec![psibase_client_plugin::envelope::Envelope {
                instance: envelope.instance,
                request: self.asked,
                to: ASKS.to_string(),
                method,
                body: psio::to_pssz(&(request,)),
                ..Default::default()
            }])
        }
    }

    /// A REQUEST THAT ENDS WHILE THE TURN HAS IT BEFORE IT ONCE MORE IS
    /// NOT BROUGHT UP AGAIN, AND THE ONE SHOWN IN ITS PLACE STAYS. The
    /// person left `r1` before (the home key), and the terminal shows
    /// the app's view for `r2`. QUEUED FOR IT, IN THIS ORDER: `r1`
    /// (presented again), `r3` (new), and `r2` (presented again while
    /// it is shown). ITS TURN TAKES ALL THREE.
    /// - `r1` is one the person left: it is ended again. IN THE BURST
    ///   THAT CARRIES, `r2` ENDS (the view, answered for `r1`, has its
    ///   plugin present `r2` for nobody): its end waits for the
    ///   terminal.
    /// - `r3` takes the place of `r2`, which is over: the view is given
    ///   up, and `r3` is shown.
    /// - `r2`, as the turn took it: IT IS OVER, AND IS PASSED OVER, by
    ///   the one end there is of it.
    /// So after the turn, and after one more: `r3` is shown and its
    /// asking waits for the person; the view was told to present three
    /// times (`r1`, `r2`, `r3`: each once); the terminal holds `r3`, and
    /// no end waits for it. Both askings for `r2` have the plugin's
    /// refusal. AND `r3` IS NOT ONE THE PERSON LEFT: decided, and then
    /// presented anew, it is shown.
    ///
    /// FAULT CAUGHT: the end of the request that is shown taken off the
    /// terminal's list where another takes its place. (Nothing then
    /// tells the turn that the `r2` it took is over: it is shown, for a
    /// decision nobody waits for, and to show it `r3`, which is live,
    /// is ended undecided and remembered as one the person left.)
    #[test]
    fn a_request_that_ends_while_the_turn_has_it_once_more_is_not_brought_up_again() {
        use crate::driver::tests::queued_at;
        let told = std::rc::Rc::new(std::cell::Cell::new(0));
        let answered = AnsweredByNumber::default();
        let view = EndsAnotherWhenAnswered {
            when: Some((3, "r2".to_string())),
            asked: 0,
            told: told.clone(),
            answered: answered.clone(),
        };
        let (mut driver, _home, mut app) =
            at_a_view_and_its_plugin("tui-over-taken-twice", Box::new(view), presents_and_ends());
        let has = |driver: &mut Driver, what: &str, request: &str| {
            let named = psio::to_pssz(&(what.to_string(), request.to_string()));
            driver.tell_view(1, ASKS, "poke", named);
            driver.settle();
        };
        let answered_to = |asking: u64| -> Vec<(String, String)> {
            let all = answered.borrow();
            let its = all.iter().filter(|(to, _)| *to == asking);
            its.map(|(_, said)| said.clone()).collect()
        };
        let named = |request: &str| format!("{ASKS} {request}");
        // THE PERSON LEAVES `r1` (asking 1); then `r2` is shown (asking 2).
        has(&mut driver, "decide", "r1");
        app.settle(&mut driver);
        press(&mut app, &mut driver, &["F1"]);
        has(&mut driver, "decide", "r2");
        app.settle(&mut driver);
        let before = shown(&app);
        // QUEUED: `r1` again (asking 3), `r3` (asking 4), `r2` again (asking 5).
        has(&mut driver, "decide", "r1");
        has(&mut driver, "decide", "r3");
        has(&mut driver, "decide", "r2");
        let queued = queued_at(&driver, 1);
        // THE TURN, AND ONE MORE.
        app.settle(&mut driver);
        let turn = (shown(&app), told.get(), waits_at(&driver, 1));
        app.settle(&mut driver);
        let stays = (shown(&app), told.get());
        let waits = (
            answered_to(2),
            answered_to(3),
            answered_to(4),
            answered_to(5),
        );
        // `r3` IS DECIDED (asking 7), and presented anew (asking 8).
        has(&mut driver, "done", "r3");
        app.settle(&mut driver);
        let back = (shown(&app), app.front.clone());
        has(&mut driver, "decide", "r3");
        app.settle(&mut driver);
        assert_eq!(
            (before, queued, turn, stays, waits, back, shown(&app)),
            (
                Some(named("r2")),
                vec![named("r1"), named("r3"), named("r2")],
                (Some(named("r3")), 3, (0, 1, 0)),
                (Some(named("r3")), 3),
                (
                    vec![refused("r2")],
                    vec![refused("r1")],
                    Vec::new(),
                    vec![refused("r2")]
                ),
                (None, Some("shop".to_string())),
                Some(named("r3"))
            )
        );
    }

    /// THE APP'S PLUGIN AS ONE THAT HAS ITS VIEW PRESENTED AND GOES ON
    /// SERVING, played: asked for a decision by its name (`decide`) it
    /// has the app's view presented for that request, and says nothing
    /// to its caller yet. NO CALLER WAITS FOR THE REQUEST IN THE BROKER:
    /// the asking is open at the plugin, and the broker keeps none for
    /// the presentation.
    fn presents_and_goes_on_serving() -> Box<dyn psibase_broker::ModuleIo> {
        use crate::driver::tests::{to_the_host, Acting};
        use psibase_client_plugin::envelope::Envelope;
        let mut number = 0u64;
        Box::new(Acting::of(move |instance, heard: &Envelope| {
            if heard.in_reply_to.is_some() || heard.method != "decide" {
                return vec![];
            }
            number += 1;
            let (request,) = psio::from_pssz::<(String,)>(&heard.body).unwrap();
            let arguments = psio::to_pssz(&("decide".to_string(), request));
            let serving = Some(heard.request);
            vec![to_the_host(instance, serving, number, "present", arguments)]
        }))
    }

    /// A TURN THAT ENDS A REQUEST NO CALLER WAITS FOR IS ONE THAT CARRIED
    /// SOMETHING. Terminal 1 shows the app's view for `r1`; its plugin
    /// goes on serving the asking and has refused nobody. Terminal 2's
    /// view asks for `r1` too, and terminal 2 has nothing to show the
    /// app's view with. A PASS OF THE LOOP, each terminal's turn in
    /// their order: terminal 1's turn finds nothing; terminal 2's takes
    /// the presentation and ends it undecided, for every terminal. No
    /// caller waited for it, so the burst after that end carries nothing;
    /// terminal 1 was told directly, and its turn was before. TERMINAL 2
    /// SAYS THAT ITS TURN CARRIED SOMETHING, so the loop gives the next
    /// step no time to wait. THE NEXT PASS: terminal 1 no longer shows
    /// the view and its person is in `shop`; and no turn of that pass
    /// says that it carried anything.
    ///
    /// FAULTS CAUGHT: a turn that ends a request saying only what its
    /// bursts carried (terminal 1 shows the view of a request that is
    /// over until something else comes); what a turn said kept past the
    /// next turn (the loop's step waits for nothing again and again).
    #[tokio::test]
    async fn a_turn_that_ends_a_request_no_caller_waits_for_is_one_that_carried_something() {
        let plugin = presents_and_goes_on_serving();
        let (mut driver, _home, [mut one, mut two], [first, second]) =
            at_two_terminals_of("tui-ends-unwaited", plugin);
        two.open.retain(|open| open != ASKS);
        asks_for(&mut driver, &first, 1, "r1", 1);
        one.settle(&mut driver);
        let shows = shown(&one);
        asks_for(&mut driver, &second, 2, "r1", 1);
        // A PASS OF THE LOOP.
        one.after(&mut driver).await;
        two.after(&mut driver).await;
        let pass = (shown(&one), one.carried(), two.carried());
        // THE NEXT PASS.
        one.after(&mut driver).await;
        two.after(&mut driver).await;
        let next = (shown(&one), one.front.clone(), one.carried(), two.carried());
        assert_eq!(
            (shows, pass, next),
            (
                Some(r1()),
                (Some(r1()), false, true),
                (None, Some("shop".to_string()), false, false)
            )
        );
    }

    /// THE CLIENT'S OWN FRAME FOR AN APP WHOSE PART FOR A TERMINAL DOES NOT
    /// FIT NAMES THE KEYS THAT LEAD BACK FROM IT, AND NO OTHER. The app's
    /// view is a module built for a newer client (read from a folder of
    /// this test's own, as `--dev` names one): it is not started, and
    /// where it would be shown the client says so in a frame of its own.
    /// WHERE THE PERSON OPENED THE APP the frame says "F1 (or Esc twice):
    /// back.", and Esc twice leads back. WHERE THE APP'S PLUGIN HAD IT
    /// PRESENTED for a decision, the home key alone leaves it (Esc twice
    /// does not leave a view that is in front for a decision), and the
    /// frame says "F1: back.": after Esc twice the person is still
    /// there, with the request still shown, and F1 leads back to where
    /// they were.
    ///
    /// FAULTS CAUGHT: the frame naming Esc twice where the app was
    /// presented; the frame naming F1 alone where the person opened the
    /// app; Esc twice leaving a view that is in front for a decision.
    #[test]
    fn the_clients_own_frame_for_an_app_that_does_not_fit_names_the_keys_that_lead_back_from_it() {
        let view = Fake::default();
        let plugin = presents_and_refuses(Default::default());
        let (mut driver, home, mut app) =
            at_a_view_and_its_plugin("tui-own-frame-keys", Box::new(view.clone()), plugin);
        // THE APP'S VIEW FOR A TERMINAL, as its folder has it: built for a newer client.
        let newest = *crate::wasm::CONTRACTS.end() as u8;
        let folder = home.0.join("asks-dev");
        let file = folder.join(crate::apps::VIEW_FILE);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, crate::wasm::tests::module(Some(newest + 1))).unwrap();
        driver.apps.dev.insert(ASKS.to_string(), folder);
        app.open.retain(|open| open != ASKS);
        // (The line of the client's frame that says the way back.)
        let says = |app: &App, driver: &Driver| {
            let text = app.grid(driver).to_text();
            let line = text.lines().find(|line| line.contains("back."));
            line.map(|line| line.trim().to_string())
        };
        // THE PERSON OPENS THE APP.
        app.open(&mut driver, ASKS).unwrap();
        let opened = says(&app, &driver);
        press(&mut app, &mut driver, &["Esc", "Esc"]);
        let left = app.front.as_deref() != Some(ASKS);
        // THE APP'S PLUGIN HAS IT PRESENTED, while the person is in `shop`.
        app.open(&mut driver, "shop").unwrap();
        asks_for(&mut driver, &view, 1, "r1", 1);
        app.settle(&mut driver);
        let presented = (shown(&app), says(&app, &driver));
        press(&mut app, &mut driver, &["Esc", "Esc"]);
        let stays = (shown(&app), app.front.clone());
        press(&mut app, &mut driver, &["F1"]);
        let back = (shown(&app), app.front.clone());
        assert_eq!(
            ((opened.as_deref(), left), presented, stays, back),
            (
                (Some("F1 (or Esc twice): back."), true),
                (Some(r1()), Some("F1: back.".to_string())),
                (Some(r1()), Some(ASKS.to_string())),
                (None, Some("shop".to_string()))
            )
        );
    }

    /// AN APP IS OPENED FOR A VIEW ONLY WHEN THAT VIEW IS IN FRONT AND THE
    /// PERSON'S LAST KEY WENT TO IT (gofractally/psibase#3106): as a link
    /// that a person followed. An `open` with no key of theirs, and one from
    /// a view behind, is dropped. (The question a browser's dock asks before
    /// an open by code is not built here.)
    #[test]
    fn an_app_is_opened_for_the_view_in_front_after_the_persons_key_and_for_no_other() {
        let (mut driver, _plugin, _home, mut app, shop, bank) = at_two_views("tui-open-heard");

        // WITH NO KEY: the view in front asks of itself. Nothing is opened, and nothing is kept
        // for the key the person gives it next. NOT IN FRONT: a view behind asks while the
        // person's key goes to the one in front. Nothing is opened either.
        will_ask_to_open(&shop, "bank");
        poked(&mut app, &mut driver, "shop");
        let of_itself = bar(&app, &driver);
        press(&mut app, &mut driver, &["x"]);
        let not_kept = bar(&app, &driver);
        app.open(&mut driver, "bank").unwrap();
        will_ask_to_open(&shop, "shop");
        driver.tell_view(1, "shop", "poke", vec![]);
        press(&mut app, &mut driver, &["x"]);
        assert_eq!(
            (
                of_itself.as_str(),
                not_kept.as_str(),
                bar(&app, &driver).as_str()
            ),
            (SHOP, SHOP, BANK)
        );

        // AFTER A KEY THE PERSON GAVE IT the app is opened, also when the view asks at a tick
        // after that key (the landing page's wait for a number's second digit).
        will_ask_to_open(&bank, "shop");
        poked(&mut app, &mut driver, "bank");
        assert_eq!(bar(&app, &driver), SHOP);

        // THE VIEW IN FRONT IS THE ONE HEARD though a view behind asked after it in the same
        // turn; and of what one view asked twice, the last is what it asked for.
        press(&mut app, &mut driver, &["x"]);
        will_ask_to_open(&shop, "nowhere");
        will_ask_to_open(&shop, "bank");
        will_ask_to_open(&bank, "nowhere");
        driver.tell_view(1, "shop", "poke", vec![]);
        driver.tell_view(1, "bank", "poke", vec![]);
        app.settle(&mut driver);
        let text = app.grid(&driver).to_text();
        assert!(
            bar(&app, &driver) == BANK && !text.contains("nowhere"),
            "{text}"
        );

        // BOTH WITH THE ONE KEY: the sign-in screen comes up, and nothing is opened under it.
        will_ask_to_open(&bank, "shop");
        will_ask_to_sign_in(&bank);
        press(&mut app, &mut driver, &["x"]);
        let both = bar(&app, &driver);
        press(&mut app, &mut driver, &["F1"]);
        assert_eq!(
            (both.as_str(), bar(&app, &driver).as_str()),
            (SIGN_IN, BANK)
        );
    }

    /// AN APP THE PERSON OPENS OR BRINGS TO THE FRONT: a moment of that
    /// app's ([`Driver::view_front`]). A subscription of its that is held
    /// since one came to nothing is asked for then, where the wait is over;
    /// inside the wait nothing is.
    #[test]
    fn an_app_brought_to_the_front_is_a_moment_of_that_app() {
        use crate::driver::tests::{Live, LIST, MARKET};
        let mut m = Live::made("tui-front");
        let mut app = a_terminal(&mut m.driver, false, (100, 20));
        app.open.push(MARKET.to_string());
        m.refused();
        m.pass(1000);
        app.open(&mut m.driver, MARKET).unwrap();
        assert!(m.sent().is_empty());
        m.pass(1000);
        app.open(&mut m.driver, MARKET).unwrap();
        assert_eq!(m.sent(), [format!("ask 2 {LIST}")]);
    }

    /// THE BAR SAYS A HELD SUBSCRIPTION OF THE APP IN FRONT: "not live" in
    /// its corner, and the reason where the view gives no hint of its own.
    /// With another app in front the bar says the socket's word: an app
    /// behind says nothing.
    #[test]
    fn the_bar_says_not_live_and_why_for_the_app_in_front_while_a_subscription_of_its_is_held() {
        use crate::driver::tests::{Live, MARKET};
        let mut m = Live::made("tui-held");
        m.driver.connection = crate::events::Connection::Live;
        m.driver.open_view(1, "shop", Box::new(Fake::streams()));
        let mut app = a_terminal(&mut m.driver, false, (100, 20));
        app.open.push(MARKET.to_string());
        app.open.push("shop".to_string());
        app.open(&mut m.driver, MARKET).unwrap();
        assert!(app.grid(&m.driver).to_text().contains("● live"));
        m.refused();
        let screen = app.grid(&m.driver).to_text();
        assert!(screen.contains("◍ not live"), "{screen}");
        assert!(
            screen.contains("updates are on hold: act here after a short wait"),
            "{screen}"
        );
        app.open(&mut m.driver, "shop").unwrap();
        let screen = app.grid(&m.driver).to_text();
        assert!(screen.contains("● live"), "{screen}");
    }
}
