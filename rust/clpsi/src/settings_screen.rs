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
//!   asks again on a clock: the terminal's loop calls [`Screen::settle`]
//!   when something came.
//! - A REFUSAL OF THE WRITE is shown under the choice in the sentence the
//!   command ends with, and the line keeps what is kept.
//! - A PERSON WHO CANNOT CHOOSE (nobody is signed in; the vault is locked
//!   or does not hold the account's keys; what is kept cannot be read) sees
//!   the three turned off, WITH THE REASON BESIDE THEM, before trying.
//! - THE TERMINAL KEEPS ITS OWN COLOURS: the appearance is how pages look,
//!   and the screen says so.

use crate::driver::Driver;
use crate::settings::{self, Change, Kept, Pending, Who, APPEARANCES};
use crate::signin::wrapped;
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

/// Where the screen stands.
enum State {
    /// The three are off: what is known all the same (it may be nothing),
    /// and why nothing can be chosen.
    Off { lines: Vec<String>, why: String },
    /// What is kept was asked for.
    Reading(Pending),
    /// What is kept, and the three to choose from.
    Shown(Kept),
    /// A choice waits to be written: what is kept until it is, the change,
    /// and which of the three it is.
    Changing {
        kept: Kept,
        change: Change,
        to: usize,
    },
}

pub struct Screen {
    seat: SeatId,
    who: Who,
    state: State,
    /// Which of the three the keys are on.
    selected: usize,
    /// Why the last choice was not written: the answer to the attempt.
    said: Option<String>,
}

impl Screen {
    /// The screen for the terminal `seat`: what is kept is asked for now
    /// (of nobody, where nobody is signed in).
    pub fn open(driver: &mut Driver, seat: SeatId) -> Screen {
        let who = Who::of(driver);
        let off = |why: String| State::Off {
            lines: Vec::new(),
            why,
        };
        let state = match settings::accepted(&who.user, None) {
            Err(why) => off(why),
            Ok(_) => match settings::read(driver, seat) {
                Ok(pending) => State::Reading(pending),
                Err(why) => off(why),
            },
        };
        Screen {
            seat,
            who,
            state,
            selected: 0,
            said: None,
        }
    }

    fn taken(&mut self) -> State {
        std::mem::replace(
            &mut self.state,
            State::Off {
                lines: Vec::new(),
                why: String::new(),
            },
        )
    }

    /// WHAT CAME SINCE: the answer to the read, or to the write. Called by
    /// the terminal's loop when something happened; nothing is waited for
    /// here.
    pub fn settle(&mut self, driver: &mut Driver) {
        self.state = match self.taken() {
            State::Reading(pending) => match settings::answer(driver, pending) {
                None => State::Reading(pending),
                Some(answer) => {
                    let vault = driver.vault().clone();
                    match settings::kept(&vault, &self.who.user, answer) {
                        Err(why) => State::Off {
                            lines: Vec::new(),
                            why,
                        },
                        Ok(kept) => match settings::could_choose(&vault, &self.who.user, &kept) {
                            Err(why) => State::Off {
                                lines: kept.lines(),
                                why,
                            },
                            Ok(()) => {
                                self.selected = kept.chosen().unwrap_or(0);
                                State::Shown(kept)
                            }
                        },
                    }
                }
            },
            State::Changing { kept, change, to } => {
                match settings::answer(driver, change.pending) {
                    None => State::Changing { kept, change, to },
                    Some(Ok(_)) => State::Shown(change.written()),
                    Some(Err(why)) => {
                        self.said = Some(why);
                        State::Shown(kept)
                    }
                }
            }
            other => other,
        };
    }

    /// A key. Esc leaves; the rest are the list's, while there is
    /// something to choose. `now_ms`: the clock, for the moment of a
    /// change.
    pub fn key(&mut self, driver: &mut Driver, key: &Key, now_ms: u64) -> Step {
        let code = key.code.as_str();
        if code == "Esc" {
            return Step::Leave;
        }
        // (Off, still reading, or a choice on its way: the keys choose nothing.)
        let State::Shown(kept) = &self.state else {
            return Step::Stay;
        };
        match code {
            "Up" | "k" => self.selected = self.selected.saturating_sub(1),
            "Down" | "j" => self.selected = (self.selected + 1).min(APPEARANCES.len() - 1),
            "Enter" => {
                self.said = None;
                let (to, vault) = (self.selected, driver.vault().clone());
                let user = &self.who.user;
                match settings::choose(
                    driver,
                    self.seat,
                    &vault,
                    user,
                    kept,
                    APPEARANCES[to],
                    now_ms,
                ) {
                    // (Kept already: nothing is written.)
                    Ok(None) => {}
                    Ok(Some(change)) => {
                        if let State::Shown(kept) = self.taken() {
                            self.state = State::Changing { kept, change, to };
                        }
                    }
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

    /// The screen is left. Nobody waits for what it asked any more: an
    /// answer that still comes is dropped. (A choice made with Enter is
    /// still written: it was the person's.)
    pub fn close(self, driver: &mut Driver) {
        match self.state {
            State::Reading(pending) => pending.let_go(driver),
            State::Changing { change, .. } => change.pending.let_go(driver),
            _ => {}
        }
    }

    /// What the status bar says the keys do here.
    pub fn hint(&self) -> &'static str {
        match self.state {
            State::Shown(_) => HINT_CHOOSE,
            State::Changing { .. } => HINT_WAIT,
            _ => "",
        }
    }

    /// The screen, as a frame for the view's region.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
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
        let (kept, on, waits_for) = match &self.state {
            State::Off { lines, .. } => (lines.clone(), false, None),
            State::Reading(_) => (vec![READING.to_string()], false, None),
            State::Shown(kept) => (kept.lines(), true, None),
            State::Changing { kept, to, .. } => (kept.lines(), false, Some(*to)),
        };
        for (i, text) in kept.iter().enumerate() {
            let text = match (i, waits_for) {
                (0, Some(to)) => {
                    format!("{text}, changing to {}…", settings::named(APPEARANCES[to]))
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
        let chosen = match &self.state {
            State::Shown(kept) | State::Changing { kept, .. } => kept.chosen(),
            _ => None,
        };
        for (i, word) in APPEARANCES.iter().enumerate() {
            let mark = if on && i == self.selected { "▸" } else { " " };
            let means = if *word == "auto" { AUTO_MEANS } else { "" };
            let kept_here = if chosen == Some(i) { "chosen" } else { "" };
            let text = format!(
                "{mark} {}  {:<7}{kept_here:<8}{means}",
                i + 1,
                settings::named(word)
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
        alices_of, read, read_then_written, scene_of, Scene, DARK, LATER, NO_FOLDER_SAID,
    };

    const WHO: &str = "signed in as alice on http://psibase.localhost:1/ (network c0ffee…)";
    const KEPT: &str = "kept in your Files, readable only by you";
    const AUTO: &str = "  2  Auto           as each device is set";
    const AUTO_OFF: &str = "~  2  Auto           as each device is set";
    const LOCKED: &str = "cannot be chosen now: the vault is locked: unlock it with its password (`clpsi vault unlock`, in a terminal)";
    const NO_KEYS: &str = "cannot be chosen now: this terminal's vault does not hold the key roots of alice: they are kept in its memory only, from a sign-in through the browser until the vault stops. Sign in through the browser again (`clpsi`, then Sign in with the browser)";
    const NO_PLACE: &str = "not changed: Home has no folder in your Files to keep it in. Allow Home its folder again in Files, under Apps, then choose again";

    /// The screen as a person reads it on a terminal `cols` wide: its rows
    /// from the top, a row that is turned off (dim) marked `~`.
    fn rows_at(screen: &Screen, cols: u16) -> Vec<String> {
        let frame = screen.frame(cols, 40);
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
    fn rows(screen: &Screen) -> Vec<String> {
        rows_at(screen, 300)
    }

    /// What the terminal's loop does after anything happened: messages are
    /// carried, and the screen looks at what came.
    fn settled(screen: &mut Screen, scene: &mut Scene) {
        scene.driver.settle();
        screen.settle(&mut scene.driver);
    }

    /// The screen of the scene's terminal (1, attached to a broker process).
    fn opened(scene: &mut Scene) -> Screen {
        let mut screen = Screen::open(&mut scene.driver, 1);
        settled(&mut screen, scene);
        screen
    }

    fn press(screen: &mut Screen, scene: &mut Scene, codes: &[&str]) {
        for code in codes {
            let key = Key {
                code: code.to_string(),
                ctrl: false,
                alt: false,
            };
            screen.key(&mut scene.driver, &key, LATER);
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
        assert_eq!(alice.home.asked(), read_then_written());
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
        // What was written is the document that was there, with the one member and the moment.
        assert_eq!(
            alice.kept().as_deref(),
            Ok(
                r#"{"v":1,"at":1766361660000,"values":{"appearance":"light","x-later":{"n":[1,2]}}}"#
            )
        );
    }

    /// Which of the three the mark is on, as the screen shows it: its number.
    fn marked(screen: &Screen) -> String {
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
    fn a_screen_that_is_left_has_nothing_kept_for_it_and_what_was_chosen_is_still_written() {
        let mut alice = alices_of("screen-left", true);
        alice.keeps(DARK);
        // Left while what is kept was still read: the answer that comes is kept for nobody.
        alice.home.takes_its_time();
        let screen = opened(&mut alice);
        screen.close(&mut alice.driver);
        alice.home.answers(&mut alice.driver);
        assert_eq!(alice.driver.own_waiting(), (0, 0));
        // Left while a choice was written: it is the person's, and is written all the same.
        let mut screen = opened(&mut alice);
        alice.home.takes_its_time();
        press(&mut screen, &mut alice, &["3", "Enter"]);
        screen.close(&mut alice.driver);
        alice.driver.settle();
        alice.home.answers(&mut alice.driver);
        assert_eq!(
            (
                alice.driver.own_waiting(),
                alice
                    .kept()
                    .is_ok_and(|kept| kept.contains(r#""appearance":"light""#))
            ),
            ((0, 0), true)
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
