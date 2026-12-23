//! THE SETTINGS, FULL SCREEN: the client's own screen.
//!
//! In a browser the dock's own page shows a person's settings. In a
//! terminal the dock has no view, and the settings are the client's to
//! show, as signing in is: this screen is drawn in the view's region, under
//! clpsi's frame; no app's module draws it or sees one of its keys. The
//! first piece: the appearance.
//!
//! It shows what `clpsi settings` prints, and the three appearances to
//! choose from with the keys of clpsi's lists (up and down, a number,
//! Enter). EVERYTHING ABOUT WHAT IS KEPT IS [`crate::settings`]'s: the
//! reading, the writing and every sentence about them. This file holds what
//! the screen itself says (its heading, what a key does) and where things
//! stand on it.
//!
//! - A CHOICE IS WRITTEN AT ENTER, once. While Home's part of the write is
//!   awaited the line of the appearance says so in place; when it is in,
//!   the line is the new one. Nothing here waits in a call, and nothing
//!   asks again on a clock: the terminal's loop calls [`Settings::settle`]
//!   when something came.
//! - WHERE ANOTHER WRITER CHANGED THE FILE FIRST (the page on another
//!   device), the write is not taken: the file is read again and the
//!   choice is put into what is there now ([`settings::Change::came`]).
//!   The line goes on saying that the choice is on its way.
//! - A CHOICE ON ITS WAY IS THE TERMINAL'S, NOT THE SCREEN'S
//!   ([`Settings`], which the terminal's loop holds for as long as its
//!   session lasts). Leaving the screen drops nothing: the choice is
//!   carried to its end as it is with the screen shown. An end that is
//!   bad is handed to the loop, in the sentence the screen would have
//!   shown; a good one says nothing. The screen opened again meanwhile
//!   shows that one choice, and takes no other beside it.
//! - A REFUSAL OF THE WRITE is shown under the choice in the sentence the
//!   command ends with, and the line keeps what is kept.
//! - A PERSON WHO CANNOT CHOOSE (nobody is signed in; the vault is locked
//!   or does not hold the account's keys; what is kept cannot be read; a
//!   later build wrote it) sees the three turned off, WITH THE REASON
//!   BESIDE THEM, before trying.
//! - THE TERMINAL KEEPS ITS OWN COLOURS: the appearance is how pages look,
//!   and the screen says so.

use crate::driver::Driver;
use crate::settings::{self, Came, Change, Kept, Pending, Who, APPEARANCES};
use crate::signin::wrapped;
use crate::vaultd::VaultClient;
use crate::views::SeatId;
use psibase_client_plugin::term::{self, Key};

/// What a key came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    /// Back to where the person was.
    Leave,
}

// THE SCREEN'S OWN WORDS (what is kept is said by `settings`).
const TITLE: &str = "Settings";
const READING: &str = "appearance: reading what is kept…";
const NOT_NOW: &str = "cannot be chosen now:";
const AUTO_MEANS: &str = "as each device is set";
const PAGES: &str = "This is how pages look. This terminal keeps its own colours.";
const HINT_CHOOSE: &str = "↑↓ or a number, then Enter: choose";
const HINT_WAIT: &str = "the choice is being written";

/// THE CLIENT'S OWN SETTINGS AT ONE TERMINAL, which the terminal's loop
/// holds for as long as its session lasts: the screen while it is shown,
/// and A CHOICE ON ITS WAY INTO THE FILE, which is not the screen's. A
/// person who chose with Enter has chosen, whether or not they stay to
/// look: the choice is carried to its end here ([`Settings::settle`]) as
/// it is with the screen shown. Where another writer changed the file
/// first it is read again and the choice is written over what is there
/// now, at most [`settings::TRIES`] writes; where what is there cannot be
/// written over, it stops and nothing is written.
pub struct Settings {
    seat: SeatId,
    /// The screen, while it is shown.
    screen: Option<Screen>,
    /// The choice on its way, shown or not. ONE AT A TIME: while it is
    /// there the screen takes no other, also when it is opened again.
    changing: Option<Change>,
}

impl Settings {
    /// Those of the terminal `seat`: no screen is shown, and nothing is on
    /// its way.
    pub fn of(seat: SeatId) -> Settings {
        Settings {
            seat,
            screen: None,
            changing: None,
        }
    }

    /// Whether the screen is shown.
    pub fn shown(&self) -> bool {
        self.screen.is_some()
    }

    /// Which of [`APPEARANCES`] is on its way into the file, while a
    /// choice is.
    pub fn changing_to(&self) -> Option<usize> {
        self.changing.as_ref().map(Change::to)
    }

    /// THE SCREEN COMES UP. It is the one screen: asked for while it is
    /// shown, nothing happens. What is kept is asked for now (of nobody,
    /// where nobody is signed in), UNLESS A CHOICE IS ON ITS WAY: then
    /// that choice is what it shows, and the file is asked for by nobody
    /// beside it.
    pub fn show(&mut self, driver: &mut Driver) {
        if self.screen.is_none() {
            self.screen = Some(Screen::open(driver, self.seat, self.changing.as_ref()));
        }
    }

    /// THE SCREEN IS LEFT (`false`: none was shown). Nobody waits for what
    /// it asked to read any more: an answer that still comes is dropped. A
    /// CHOICE ON ITS WAY STAYS: it was the person's, and is carried to its
    /// end ([`Settings::settle`]).
    pub fn leave(&mut self, driver: &mut Driver) -> bool {
        match self.screen.take() {
            Some(screen) => {
                screen.close(driver);
                true
            }
            None => false,
        }
    }

    /// A key, for the screen that is shown (with none, it is nobody's).
    pub fn key(&mut self, driver: &mut Driver, key: &Key) -> Step {
        match self.screen.as_mut() {
            Some(screen) => screen.key(driver, self.seat, key, &mut self.changing),
            None => Step::Stay,
        }
    }

    /// WHAT CAME SINCE: the answer to the screen's read, and what came for
    /// a choice on its way, WITH THE SCREEN SHOWN OR NOT. Called by the
    /// terminal's loop when something happened; nothing is waited for
    /// here. Returned: WHY THE CHOICE WAS NOT WRITTEN, WHERE NO SCREEN IS
    /// SHOWN TO SAY IT, in the sentence the screen would have shown: the
    /// loop's to say. A choice that is written with no screen shown says
    /// nothing.
    pub fn settle(&mut self, driver: &mut Driver) -> Option<String> {
        if let Some(screen) = self.screen.as_mut() {
            screen.settle(driver);
        }
        let mut change = self.changing.take()?;
        let (vault, user) = (driver.vault().clone(), driver.user.clone());
        let came = loop {
            let awaited = change.pending;
            match change.came(driver, self.seat, &vault, &user) {
                // (It asked again, for the file or to write over it. That is carried now, and
                // what came for it is looked at: nothing else may turn the loop for it.)
                Came::Waits(next) if next.pending != awaited => {
                    change = next;
                    driver.settle();
                }
                came => break came,
            }
        };
        match (came, self.screen.as_mut()) {
            (Came::Waits(change), _) => self.changing = Some(change),
            (Came::Done(kept), Some(screen)) => screen.state = State::Shown(kept),
            (Came::Done(_), None) => {}
            (Came::Not(why, read), Some(screen)) => screen.not_written(&vault, why, read),
            (Came::Not(why, _), None) => return Some(why),
        }
        None
    }

    /// What the status bar says the keys do on the screen.
    pub fn hint(&self) -> &'static str {
        match &self.screen {
            Some(screen) => screen.hint(self.changing.is_some()),
            None => "",
        }
    }

    /// The screen, as a frame for the view's region. None: it is not shown.
    pub fn frame(&self, cols: u16, rows: u16) -> Option<term::Frame> {
        let screen = self.screen.as_ref()?;
        Some(screen.frame(cols, rows, self.changing.as_ref()))
    }
}

/// WHAT THE WHOLE SCREEN SAYS WHILE CLPSI IS BEING LEFT AND A CHOICE IS ON
/// ITS WAY (`to`: which of [`APPEARANCES`]): what is waited for, and how
/// to leave without waiting.
pub fn leaving(to: usize) -> Vec<String> {
    vec![
        format!(
            "clpsi: the appearance you chose ({}) is being written to your settings.",
            settings::named(to)
        ),
        String::new(),
        "clpsi leaves when it is written.".to_string(),
        "Ctrl-C leaves now: the choice may then not be written.".to_string(),
    ]
}

/// Where the screen stands, apart from a choice on its way (which is not
/// the screen's: [`Settings`]).
enum State {
    /// The three are off: what is known all the same (it may be nothing),
    /// and why nothing can be chosen.
    Off { lines: Vec<String>, why: String },
    /// What is kept was asked for.
    Reading(Pending),
    /// What is kept, and the three to choose from.
    Shown(Kept),
}

struct Screen {
    who: Who,
    state: State,
    /// Which of the three the keys are on.
    selected: usize,
    /// Why the last choice was not written: the answer to the attempt.
    said: Option<String>,
}

impl Screen {
    /// The screen for the terminal `seat`: what is kept is asked for now
    /// (of nobody, where nobody is signed in). With a choice on its way
    /// (`changing`) nothing is asked: the screen shows that choice, the
    /// mark is on what was chosen, and what the file says then comes with
    /// the choice's end.
    fn open(driver: &mut Driver, seat: SeatId, changing: Option<&Change>) -> Screen {
        let who = Who::of(driver);
        let off = |why: String| State::Off {
            lines: Vec::new(),
            why,
        };
        let (state, selected) = match changing {
            Some(change) => (State::Shown(change.over().clone()), change.to()),
            None => match settings::accepted(&who.user, None) {
                Err(why) => (off(why), 0),
                Ok(_) => match settings::read(driver, seat) {
                    Ok(pending) => (State::Reading(pending), 0),
                    Err(why) => (off(why), 0),
                },
            },
        };
        Screen {
            who,
            state,
            selected,
            said: None,
        }
    }

    /// What was read: the three to choose from, or off with why, where a
    /// choice could not be written over it.
    fn read(&self, vault: &VaultClient, kept: Kept) -> State {
        match settings::could_choose(vault, &self.who.user, &kept) {
            Err(why) => State::Off {
                lines: kept.lines(),
                why,
            },
            Ok(()) => State::Shown(kept),
        }
    }

    /// The answer to the screen's read, once it has come.
    fn settle(&mut self, driver: &mut Driver) {
        let State::Reading(pending) = &self.state else {
            return;
        };
        let Some(answer) = settings::answer(driver, *pending) else {
            return;
        };
        let vault = driver.vault().clone();
        self.state = match settings::kept(&vault, &self.who.user, answer) {
            // (What is there cannot be read: nothing of it is shown.)
            Err(why) => State::Off {
                lines: Vec::new(),
                why,
            },
            Ok(kept) => {
                self.selected = kept.chosen().unwrap_or(0);
                self.read(&vault, kept)
            }
        };
    }

    /// A choice was not written, and why. `read`: what the file said when
    /// it was last read, which is shown, with why under the choice (where
    /// nothing can be chosen over it: with why not beside the three). None:
    /// what is there now cannot be read, and nothing of it is shown.
    fn not_written(&mut self, vault: &VaultClient, why: String, read: Option<Kept>) {
        self.state = match read {
            None => State::Off {
                lines: Vec::new(),
                why,
            },
            Some(kept) => {
                let state = self.read(vault, kept);
                if let State::Shown(_) = state {
                    self.said = Some(why);
                }
                state
            }
        };
    }

    /// A key. Esc leaves; the rest are the list's, while there is
    /// something to choose. A choice made with Enter is handed to
    /// `changing`: it is the terminal's from then on.
    fn key(
        &mut self,
        driver: &mut Driver,
        seat: SeatId,
        key: &Key,
        changing: &mut Option<Change>,
    ) -> Step {
        let code = key.code.as_str();
        if code == "Esc" {
            return Step::Leave;
        }
        // (Off, still reading, or a choice on its way: the keys choose nothing.)
        let (State::Shown(kept), None) = (&self.state, &changing) else {
            return Step::Stay;
        };
        match code {
            "Up" | "k" => self.selected = self.selected.saturating_sub(1),
            "Down" | "j" => self.selected = (self.selected + 1).min(APPEARANCES.len() - 1),
            "Enter" => {
                self.said = None;
                let (to, vault) = (self.selected, driver.vault().clone());
                let user = &self.who.user;
                match settings::choose(driver, seat, &vault, user, kept, to) {
                    // (Kept already: nothing is written.)
                    Ok(None) => {}
                    Ok(Some(change)) => *changing = Some(change),
                    Err(why) => self.said = Some(why),
                }
            }
            // A number marks one of the three; Enter still chooses it.
            _ => {
                if let Some(place) = code
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=APPEARANCES.len()).contains(n))
                {
                    self.selected = place - 1;
                }
            }
        }
        Step::Stay
    }

    /// The screen is left. Nobody waits for what it asked to read any
    /// more: an answer that still comes is dropped. (A choice on its way
    /// is not the screen's, and stays.)
    fn close(self, driver: &mut Driver) {
        if let State::Reading(pending) = self.state {
            pending.let_go(driver);
        }
    }

    /// What the status bar says the keys do here (`changing`: a choice is
    /// on its way).
    fn hint(&self, changing: bool) -> &'static str {
        match (&self.state, changing) {
            (_, true) => HINT_WAIT,
            (State::Shown(_), false) => HINT_CHOOSE,
            _ => "",
        }
    }

    /// The screen, as a frame for the view's region, with the choice that
    /// is on its way.
    fn frame(&self, cols: u16, rows: u16, changing: Option<&Change>) -> term::Frame {
        let fits = (cols as usize).saturating_sub(4).max(1);
        let mut runs = Vec::new();
        let mut y = 1u16;
        let mut line = |y: &mut u16, text: String, fg: term::Color, style: u16| {
            runs.push(term::Run {
                x: 2,
                y: *y,
                text,
                fg,
                bg: 0,
                style,
            });
            *y += 1;
        };
        line(&mut y, TITLE.to_string(), 15, term::style::BOLD);
        if !self.who.user.is_empty() {
            for row in wrapped(&self.who.line(), fits) {
                line(&mut y, row, 9, 0);
            }
        }
        y += 1;
        // What is kept: the lines `clpsi settings` prints, the first of them
        // saying in place that a choice is on its way.
        let (kept, on, waits_for) = match (changing, &self.state) {
            (Some(change), _) => (change.over().lines(), false, Some(change.to())),
            (None, State::Off { lines, .. }) => (lines.clone(), false, None),
            (None, State::Reading(_)) => (vec![READING.to_string()], false, None),
            (None, State::Shown(kept)) => (kept.lines(), true, None),
        };
        for (i, text) in kept.iter().enumerate() {
            let text = match (i, waits_for) {
                (0, Some(to)) => {
                    format!("{text}, changing to {}…", settings::named(to))
                }
                _ => text.clone(),
            };
            for row in wrapped(&text, fits) {
                line(&mut y, row, if i == 0 { 0 } else { 9 }, 0);
            }
        }
        if !kept.is_empty() {
            y += 1;
        }
        // The three. Off: dim, no mark, and the reason under them.
        let chosen = match (changing, &self.state) {
            (Some(change), _) => change.over().chosen(),
            (None, State::Shown(kept)) => kept.chosen(),
            _ => None,
        };
        for (i, word) in APPEARANCES.iter().enumerate() {
            let mark = if on && i == self.selected { "▸" } else { " " };
            let means = if *word == "auto" { AUTO_MEANS } else { "" };
            let kept_here = if chosen == Some(i) { "chosen" } else { "" };
            let text = format!(
                "{mark} {}  {:<7}{kept_here:<8}{means}",
                i + 1,
                settings::named(i)
            );
            let style = match (on, i == self.selected) {
                (true, true) => term::style::BOLD,
                (true, false) => 0,
                (false, _) => term::style::DIM,
            };
            line(&mut y, text.trim_end().to_string(), 0, style);
        }
        if let State::Off { why, .. } = &self.state {
            for row in wrapped(&format!("{NOT_NOW} {why}"), fits) {
                line(&mut y, row, 0, 0);
            }
        }
        y += 1;
        line(&mut y, PAGES.to_string(), 9, 0);
        if let Some(why) = &self.said {
            y += 1;
            for row in wrapped(why, fits) {
                line(&mut y, row, 0, term::style::BOLD);
            }
        }
        term::Frame {
            cols,
            rows,
            runs,
            cursor: None,
            hits: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{
        alices_of, read, read_then_written, scene_of, vector, with_appearance, Scene, DARK, LATER,
        LIGHT, NO_FOLDER_SAID,
    };

    const WHO: &str = "signed in as alice on http://psibase.localhost:1/ (network c0ffee…)";
    const KEPT: &str = "kept in your Files, readable only by you";
    const AUTO: &str = "  2  Auto           as each device is set";
    const AUTO_OFF: &str = "~  2  Auto           as each device is set";
    const LOCKED: &str = "cannot be chosen now: the vault is locked: unlock it with its password (`clpsi vault unlock`, in a terminal)";
    const NO_KEYS: &str = "cannot be chosen now: this terminal's vault does not hold the key roots of alice: they are kept in its memory only, from a sign-in through the browser until the vault stops. Sign in through the browser again (`clpsi`, then Sign in with the browser)";
    const NO_PLACE: &str = "not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";
    const NEWER: &str = "cannot be chosen now: a newer version wrote what your Files keep as Home's settings, and this clpsi cannot change it without losing what it does not know";

    /// The screen as a person reads it on a terminal `cols` wide: its rows
    /// from the top, a row that is turned off (dim) marked `~`.
    fn rows_at(screen: &Settings, cols: u16) -> Vec<String> {
        let frame = screen.frame(cols, 40).expect("the screen is shown");
        let last = frame.runs.iter().map(|run| run.y).max().unwrap_or(0);
        (1..=last)
            .map(|y| {
                frame
                    .runs
                    .iter()
                    .filter(|run| run.y == y)
                    .map(|run| match run.style == term::style::DIM {
                        true => format!("~{}", run.text),
                        false => run.text.clone(),
                    })
                    .collect()
            })
            .collect()
    }

    /// (Wide enough that no sentence is broken.)
    fn rows(screen: &Settings) -> Vec<String> {
        rows_at(screen, 300)
    }

    /// What the terminal's loop does after anything happened: messages are
    /// carried, and its settings look at what came. Returned: what they
    /// hand the loop to say.
    fn settled(screen: &mut Settings, scene: &mut Scene) -> Option<String> {
        scene.driver.settle();
        screen.settle(&mut scene.driver)
    }

    /// The settings of the scene's terminal (1, attached to a broker
    /// process), their screen shown.
    fn opened(scene: &mut Scene) -> Settings {
        let mut screen = Settings::of(1);
        screen.show(&mut scene.driver);
        settled(&mut screen, scene);
        screen
    }

    fn press(screen: &mut Settings, scene: &mut Scene, codes: &[&str]) {
        for code in codes {
            let key = Key {
                code: code.to_string(),
                ctrl: false,
                alt: false,
            };
            screen.key(&mut scene.driver, &key);
            settled(screen, scene);
        }
    }

    #[test]
    fn the_screen_shows_what_is_kept_and_the_three_with_the_one_that_is_chosen() {
        let mut alice = alices_of("screen-shown", true);
        alice.keeps(DARK);
        let screen = opened(&mut alice);
        assert_eq!(
            rows(&screen),
            [
                "Settings",
                WHO,
                "",
                "appearance: Dark",
                KEPT,
                "",
                "▸ 1  Dark   chosen",
                AUTO,
                "  3  Light",
                "",
                PAGES
            ]
        );
    }

    #[test]
    fn where_nothing_was_chosen_that_is_said_and_none_of_the_three_is_marked_chosen() {
        let mut alice = alices_of("screen-none", true);
        let screen = opened(&mut alice);
        assert_eq!(
            rows(&screen)[3..9],
            [
                "appearance: not chosen yet",
                "once chosen, it is kept in your Files, readable only by you",
                "",
                "▸ 1  Dark",
                AUTO,
                "  3  Light"
            ]
        );
    }

    #[test]
    fn a_choice_is_written_once_and_only_at_enter_and_the_line_says_in_place_that_it_waits() {
        let mut alice = alices_of("screen-choice", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // The keys of a list move the mark, and write nothing.
        press(&mut screen, &mut alice, &["Down", "j"]);
        assert_eq!(
            (rows(&screen)[8].as_str(), alice.home.asked()),
            ("▸ 3  Light", read(1))
        );
        // Enter writes. While Home's part of it waits, the line says so in place and the three are off.
        alice.home.takes_its_time();
        press(&mut screen, &mut alice, &["Enter"]);
        assert_eq!(
            rows(&screen)[3..9],
            [
                "appearance: Dark, changing to Light…",
                KEPT,
                "",
                "~  1  Dark   chosen",
                AUTO_OFF,
                "~  3  Light"
            ]
        );
        // Keys pressed meanwhile choose nothing: it is written once.
        press(&mut screen, &mut alice, &["Up", "Enter", "1", "Enter"]);
        assert_eq!(alice.home.asked(), read_then_written(1));
        // The write is in: the line is the new one, and the three are on again.
        alice.home.answers(&mut alice.driver);
        settled(&mut screen, &mut alice);
        assert_eq!(
            rows(&screen)[3..9],
            [
                "appearance: Light",
                KEPT,
                "",
                "  1  Dark",
                AUTO,
                "▸ 3  Light  chosen"
            ]
        );
        // What was written is the record that was there with the one member: a line of Home's
        // vectors file.
        assert_eq!(alice.kept(), Ok(vector(LIGHT)));
    }

    #[test]
    fn a_choice_made_after_another_writer_changed_the_file_is_put_into_what_is_there_now() {
        let mut alice = alices_of("screen-both", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // The page on another device writes another member, after the screen read the file.
        alice.keeps("media");
        // (Home takes its time, and answers the write alone at first: what stands on the screen
        // between the write that was not taken and the file's coming is seen.)
        alice.home.takes_its_time();
        press(&mut screen, &mut alice, &["3", "Enter"]);
        alice.home.answers_one(&mut alice.driver);
        settled(&mut screen, &mut alice);
        // The write was not taken, and the file is asked for again: the line still says that the
        // choice is on its way.
        assert_eq!(
            (rows(&screen)[3].as_str(), alice.home.asked()),
            (
                "appearance: Dark, changing to Light…",
                [read_then_written(1), read(1)].concat()
            )
        );
        // The file came, and then the answer to the write over what it says now.
        alice.home.answers(&mut alice.driver);
        settled(&mut screen, &mut alice);
        assert_eq!(
            (&rows(&screen)[3..9], alice.home.asked()),
            (
                &[
                    "appearance: Light",
                    KEPT,
                    "",
                    "  1  Dark",
                    AUTO,
                    "▸ 3  Light  chosen"
                ]
                .map(str::to_string)[..],
                read_then_written(2)
            )
        );
        // Both changes are in the file: the other writer's member, and the appearance.
        assert_eq!(alice.kept(), Ok(with_appearance("media", 2)));
    }

    #[test]
    fn a_choice_that_was_outrun_three_times_is_said_under_the_choice_with_what_was_read_last() {
        let mut alice = alices_of("screen-outrun", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // Somebody else writes after the screen's read, and again after each read that follows.
        alice.keeps("reach");
        for line in ["media", "asks"] {
            alice
                .home
                .another_writes_after_the_read(alice.sealed(&vector(line)));
        }
        press(&mut screen, &mut alice, &["3", "Enter"]);
        // What was read last had no appearance chosen; the three are on again.
        assert_eq!(
            (
                &rows(&screen)[3..9],
                rows(&screen).last().map(String::as_str),
                alice.home.asked()
            ),
            (
                &[
                    "appearance: not chosen yet",
                    "once chosen, it is kept in your Files, readable only by you",
                    "",
                    "  1  Dark",
                    AUTO,
                    "▸ 3  Light"
                ]
                .map(str::to_string)[..],
                Some("not changed: what your Files keep as Home's settings was changed from somewhere else each of the 3 times this was written. Nothing was written: choose again"),
                read_then_written(3)
            )
        );
    }

    #[test]
    fn what_a_later_build_wrote_is_shown_and_the_three_are_off_with_why() {
        let off = ["~  1  Dark", AUTO_OFF, "~  3  Light"];
        let shown_off: Vec<String> = [
            &["appearance: Light", KEPT, ""][..],
            &off[..],
            &[NEWER, "", PAGES][..],
        ]
        .concat()
        .into_iter()
        .map(str::to_string)
        .collect();
        // It is there when the screen comes up: Enter writes nothing.
        let mut alice = alices_of("screen-later", true);
        alice.keeps(LATER);
        let was = alice.home.file();
        let mut screen = opened(&mut alice);
        press(&mut screen, &mut alice, &["1", "Enter"]);
        assert_eq!(
            (
                &rows(&screen)[3..],
                alice.home.asked(),
                alice.home.file() == was
            ),
            (&shown_off[..], read(1), true)
        );
        // It is written by another device after the screen read the file: the choice finds it at
        // its second read, and leaves it.
        let mut alice = alices_of("screen-later-between", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        alice.keeps(LATER);
        let was = alice.home.file();
        press(&mut screen, &mut alice, &["2", "Enter"]);
        assert_eq!(
            (
                &rows(&screen)[3..],
                alice.home.asked(),
                alice.home.file() == was
            ),
            (
                &shown_off[..],
                [read_then_written(1), read(1)].concat(),
                true
            )
        );
    }

    #[test]
    fn what_cannot_be_read_at_the_second_read_is_not_shown_and_the_three_are_off_with_why() {
        let mut alice = alices_of("screen-unread-between", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // Another device's newer Home wrote its own version's record meanwhile.
        alice.keeps_plain(&[3, 0, 2, 3, 0, 0]);
        press(&mut screen, &mut alice, &["3", "Enter"]);
        assert_eq!(
            rows(&screen)[2..],
            [
                "",
                "~  1  Dark",
                AUTO_OFF,
                "~  3  Light",
                "cannot be chosen now: what your Files keep as Home's settings is written by a newer version (2; this one knows 1). It is left as it is: nothing is shown and nothing is written",
                "",
                PAGES
            ]
        );
    }

    /// Which of the three the mark is on, as the screen shows it: its number.
    fn marked(screen: &Settings) -> String {
        rows(screen)
            .iter()
            .filter(|row| row.starts_with('▸'))
            .filter_map(|row| row.chars().nth(2))
            .collect()
    }

    #[test]
    fn the_keys_of_a_list_move_the_mark_within_the_three_and_write_nothing() {
        let mut alice = alices_of("screen-keys", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // Down and j, k and Up, each to the end of the three and no further; a number that is one of
        // the three, two that are not, and one that is.
        let mut marks = String::new();
        for code in ["Down", "j", "Down", "k", "Up", "Up", "3", "4", "0", "2"] {
            press(&mut screen, &mut alice, &[code]);
            marks.push_str(&marked(&screen));
        }
        assert_eq!(
            (marks.as_str(), alice.home.asked()),
            ("2332113332", read(1))
        );
    }

    #[test]
    fn until_what_is_kept_has_come_the_screen_says_it_is_read_and_nothing_can_be_chosen() {
        let mut alice = alices_of("screen-reading", true);
        alice.keeps(DARK);
        alice.home.takes_its_time();
        let mut screen = opened(&mut alice);
        press(&mut screen, &mut alice, &["Down", "Enter"]);
        assert_eq!(
            (&rows(&screen)[3..8], alice.home.asked()),
            (
                &[
                    "appearance: reading what is kept…",
                    "",
                    "~  1  Dark",
                    AUTO_OFF,
                    "~  3  Light"
                ]
                .map(str::to_string)[..],
                read(1)
            )
        );
        // It has come: what is kept is shown, and the mark is on it.
        alice.home.answers(&mut alice.driver);
        settled(&mut screen, &mut alice);
        assert_eq!(
            rows(&screen)[3..7],
            ["appearance: Dark", KEPT, "", "▸ 1  Dark   chosen"]
        );
    }

    #[test]
    fn a_vault_locked_after_the_screen_came_up_refuses_the_choice_in_its_own_sentence() {
        let mut alice = alices_of("screen-locked-later", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        alice.vault.lock_now().unwrap();
        press(&mut screen, &mut alice, &["3", "Enter"]);
        assert_eq!(
            (
                rows(&screen)[3].as_str(),
                rows(&screen).last().map(String::as_str),
                alice.home.asked()
            ),
            (
                "appearance: Dark",
                Some(&LOCKED["cannot be chosen now: ".len()..]),
                read(1)
            )
        );
    }

    #[test]
    fn a_screen_left_while_it_reads_has_nothing_kept_for_it() {
        let mut alice = alices_of("screen-left", true);
        alice.keeps(DARK);
        // Left while what is kept was still read: the answer that comes is kept for nobody.
        alice.home.takes_its_time();
        let mut screen = opened(&mut alice);
        screen.leave(&mut alice.driver);
        alice.home.answers(&mut alice.driver);
        assert_eq!(alice.driver.own_waiting(), (0, 0));
    }

    /// A CHOICE MADE WITH ENTER IS THE PERSON'S, SCREEN OR NO SCREEN: left
    /// while its write is on its way, it is carried to its end. Where
    /// another writer changed the file first, the file is read again and
    /// the choice is put into what is there now, with nobody at the
    /// screen; and an end that is good says nothing.
    #[test]
    fn a_choice_whose_screen_was_left_is_carried_to_its_end_and_a_good_end_says_nothing() {
        let mut alice = alices_of("screen-left-carried", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        // The page on another device writes another member after the screen's read, and Home takes
        // its time over the write: the screen is left while the choice is on its way.
        alice.keeps("media");
        alice.home.takes_its_time();
        press(&mut screen, &mut alice, &["3", "Enter"]);
        let left = screen.leave(&mut alice.driver);
        assert_eq!(
            (
                left,
                screen.shown(),
                screen.changing_to(),
                alice.home.asked()
            ),
            (true, false, Some(2), read_then_written(1))
        );
        // The write is not taken: the file is read again, and the choice is written over what it
        // says now. Both changes are in the file, nothing is said, and nothing stays kept for it.
        alice.home.answers(&mut alice.driver);
        let said = [
            settled(&mut screen, &mut alice),
            settled(&mut screen, &mut alice),
        ];
        assert_eq!(
            (
                said,
                screen.changing_to(),
                alice.home.asked(),
                alice.kept(),
                alice.driver.own_waiting()
            ),
            (
                [None, None],
                None,
                read_then_written(2),
                Ok(with_appearance("media", 2)),
                (0, 0)
            )
        );
    }

    /// AN END THAT IS BAD, WITH THE SCREEN GONE, IS HANDED TO THE LOOP in
    /// the sentence the screen would have shown, once, and nothing was
    /// written over what is there: outrun by other writers three times; a
    /// later build's record, and what is no record, found when the file
    /// is read again; a write that Home refuses.
    #[test]
    fn a_bad_end_with_the_screen_gone_is_handed_to_the_loop_in_the_screens_sentence_once() {
        let outrun = "not changed: what your Files keep as Home's settings was changed from somewhere else each of the 3 times this was written. Nothing was written: choose again";
        let newer = &NEWER["cannot be chosen now: ".len()..];
        let no_record = "what your Files keep as Home's settings is written by a newer version (2; this one knows 1). It is left as it is: nothing is shown and nothing is written";
        let mut heard = Vec::new();
        for case in 0..4 {
            let mut alice = alices_of(&format!("screen-left-bad-{case}"), true);
            alice.keeps(DARK);
            let mut screen = opened(&mut alice);
            // What happens to the file after the screen's read.
            match case {
                0 => {
                    alice.keeps("reach");
                    for line in ["media", "asks"] {
                        alice
                            .home
                            .another_writes_after_the_read(alice.sealed(&vector(line)));
                    }
                }
                1 => alice.keeps(LATER),
                2 => alice.keeps_plain(&[3, 0, 2, 3, 0, 0]),
                _ => alice.home.refuses_a_write(Some(NO_FOLDER_SAID)),
            }
            alice.home.takes_its_time();
            // (Auto where a later build's record is found: that record says Light already.)
            let chosen = if case == 1 { "2" } else { "3" };
            press(&mut screen, &mut alice, &[chosen, "Enter"]);
            screen.leave(&mut alice.driver);
            alice.home.answers(&mut alice.driver);
            let said = [
                settled(&mut screen, &mut alice),
                settled(&mut screen, &mut alice),
            ];
            heard.push((said, screen.changing_to(), alice.home.asked(), alice.kept()));
        }
        let once = |sentence: &str| [Some(sentence.to_string()), None];
        assert_eq!(
            heard,
            [
                (once(outrun), None, read_then_written(3), Ok(vector("asks"))),
                (
                    once(newer),
                    None,
                    [read_then_written(1), read(1)].concat(),
                    Ok(vector(LATER))
                ),
                (
                    once(no_record),
                    None,
                    [read_then_written(1), read(1)].concat(),
                    Ok(vec![3, 0, 2, 3, 0, 0])
                ),
                (once(NO_PLACE), None, read_then_written(1), Ok(vector(DARK))),
            ]
        );
    }

    /// THE SCREEN OPENED AGAIN WHILE A CHOICE IS ON ITS WAY SHOWS THAT ONE
    /// CHOICE, and takes no other beside it: it asks nobody for the file,
    /// its keys choose nothing, and when the choice is written the line
    /// is the new one, with the mark on what was chosen.
    #[test]
    fn the_screen_opened_again_shows_the_one_choice_on_its_way_and_takes_no_other() {
        let mut alice = alices_of("screen-again", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        alice.home.takes_its_time();
        press(&mut screen, &mut alice, &["3", "Enter"]);
        screen.leave(&mut alice.driver);
        screen.show(&mut alice.driver);
        settled(&mut screen, &mut alice);
        assert_eq!(
            (&rows(&screen)[3..9], screen.hint(), alice.home.asked()),
            (
                &[
                    "appearance: Dark, changing to Light…",
                    KEPT,
                    "",
                    "~  1  Dark   chosen",
                    AUTO_OFF,
                    "~  3  Light"
                ]
                .map(str::to_string)[..],
                "the choice is being written",
                read_then_written(1)
            )
        );
        // Enter (the mark is on Light, which is on its way) and the keys after it choose nothing:
        // it is written once.
        press(&mut screen, &mut alice, &["Enter", "1", "Enter"]);
        assert_eq!(alice.home.asked(), read_then_written(1));
        // It is written: the line is the new one, and the three are on again.
        alice.home.answers(&mut alice.driver);
        settled(&mut screen, &mut alice);
        assert_eq!(
            (&rows(&screen)[3..9], alice.kept()),
            (
                &[
                    "appearance: Light",
                    KEPT,
                    "",
                    "  1  Dark",
                    AUTO,
                    "▸ 3  Light  chosen"
                ]
                .map(str::to_string)[..],
                Ok(vector(LIGHT))
            )
        );
    }

    #[test]
    fn a_choice_of_what_is_kept_writes_nothing() {
        let mut alice = alices_of("screen-same", true);
        alice.keeps(DARK);
        let mut screen = opened(&mut alice);
        press(&mut screen, &mut alice, &["Enter"]);
        assert_eq!(alice.home.asked(), read(1));
    }

    #[test]
    fn who_cannot_choose_sees_the_three_off_and_why_beside_them_before_trying() {
        let off = ["~  1  Dark", AUTO_OFF, "~  3  Light"];
        // Nobody is signed in.
        let mut nobody = scene_of("screen-nobody", "", true);
        let screen = opened(&mut nobody);
        assert_eq!(
            rows(&screen),
            [
                &["Settings", ""][..],
                &off[..],
                &[
                    "cannot be chosen now: sign in first: the settings are an account's on a network",
                    "",
                    PAGES
                ][..]
            ]
            .concat()
        );

        // The vault is locked and there is a file: nothing of it can be shown.
        let mut alice = alices_of("screen-locked", true);
        alice.keeps(DARK);
        alice.vault.lock_now().unwrap();
        let screen = opened(&mut alice);
        assert_eq!(
            rows(&screen)[2..],
            [&[""][..], &off[..], &[LOCKED, "", PAGES][..]].concat()
        );

        // Locked, and no file yet: what is known is said (nothing was chosen), and why it cannot be now.
        let mut alice = alices_of("screen-locked-new", true);
        alice.vault.lock_now().unwrap();
        let screen = opened(&mut alice);
        assert_eq!(
            rows(&screen)[3..10],
            [
                "appearance: not chosen yet",
                "once chosen, it is kept in your Files, readable only by you",
                "",
                off[0],
                off[1],
                off[2],
                LOCKED
            ]
        );

        // The vault was never handed the account's keys (the sign-in was with a key's file): with a file ...
        let mut by_file = scene_of("screen-by-file", "alice", true);
        by_file.home.keeps(b"sealed where the keys are".to_vec());
        let screen = opened(&mut by_file);
        assert_eq!(rows(&screen)[3..7], [off[0], off[1], off[2], NO_KEYS]);
        // ... and with none yet.
        let mut by_file = scene_of("screen-by-file-new", "alice", true);
        let screen = opened(&mut by_file);
        assert_eq!(
            rows(&screen)[3..10],
            [
                "appearance: not chosen yet",
                "once chosen, it is kept in your Files, readable only by you",
                "",
                off[0],
                off[1],
                off[2],
                NO_KEYS
            ]
        );
    }

    #[test]
    fn a_write_that_is_refused_is_said_under_the_choice_and_the_line_keeps_what_is_kept() {
        let mut alice = alices_of("screen-refused", true);
        alice.keeps(DARK);
        alice.home.refuses_a_write(Some(NO_FOLDER_SAID));
        let mut screen = opened(&mut alice);
        // (A number marks one of the three; Enter chooses it.)
        press(&mut screen, &mut alice, &["3", "Enter"]);
        assert_eq!(
            rows(&screen)[3..],
            [
                "appearance: Dark",
                KEPT,
                "",
                "  1  Dark   chosen",
                AUTO,
                "▸ 3  Light",
                "",
                PAGES,
                "",
                NO_PLACE
            ]
        );
        // On a narrow terminal the sentence is laid to its width, whole.
        let narrow = rows_at(&screen, 60);
        let said = &narrow[narrow.len() - 3..];
        assert_eq!(
            (
                said.iter()
                    .map(|row| row.chars().count() <= 56)
                    .collect::<Vec<_>>(),
                said.join(" ")
            ),
            (vec![true; 3], NO_PLACE.to_string())
        );
        // Chosen again when Home can write: it is written, and the sentence is gone.
        alice.home.refuses_a_write(None);
        press(&mut screen, &mut alice, &["Enter"]);
        assert_eq!(
            (
                rows(&screen)[3].as_str(),
                rows(&screen).last().map(String::as_str)
            ),
            ("appearance: Light", Some(PAGES))
        );
    }
}
