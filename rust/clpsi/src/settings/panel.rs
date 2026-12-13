//! Settings as one of clpsi's own full-screen pages.
//!
//! The same screens as `clpsi settings …` prints, from the same blocks,
//! with the keys in place of typing: an arrow stands at a row, and Enter
//! runs THE COMMAND SHOWN UNDER THAT ROW, through the same `run_line` a
//! typed line goes through. There is no second set of presses here, so
//! the page cannot do what the command line cannot, or do it differently.
//!
//!   - a row whose command has something to fill in (`<seconds>`,
//!     `dark|auto|light`) opens a line with the fixed words typed already;
//!   - a press that needs a secret (the vault's password) asks for it on
//!     the page's last line, and shows a dot for each character;
//!   - Esc goes back one page, and from the list of sections it leaves.
//!
//! The page is the client's, like its sign-in screen: it is drawn in the
//! view's region, and while it is shown every key is its own (`tui.rs`).
//! "Sign out" is not done here: the page says it was pressed
//! ([`Step::SignOut`]), and the terminal that shows the page signs out as
//! it does from its own home screen.

use super::hooks::Hooks;
use super::screens::Filter;
use super::text::{cut, lay, safe, Line, Tone};
use super::{blocks, commands, draw, run_line, Place, NARROWEST, WIDE};
use psibase_client_plugin::term::{self, Key};
use unicode_width::UnicodeWidthStr;

/// What a key left to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Stay,
    Leave,
    /// "Sign out" was pressed: the terminal signs out, its own way.
    SignOut,
}

/// The press that is the terminal's to do.
pub const SIGN_OUT: &str = "clpsi settings vault sign-out";

/// What stands for a character of a secret.
pub const DOT: char = '\u{2022}';

struct Typing {
    template: String,
    text: String,
}

struct Asking {
    line: String,
    prompt: String,
    given: Vec<String>,
    text: String,
}

/// A command with something to fill in.
fn to_fill(command: &str) -> bool {
    command.contains(['<', '[', '|'])
}

pub struct Panel<H: Hooks> {
    pub hooks: H,
    place: Place,
    /// Which of the place's commands the arrow is at.
    at: usize,
    /// Where a place with no command is scrolled to.
    scroll: usize,
    said: Option<(String, Tone)>,
    typing: Option<Typing>,
    asking: Option<Asking>,
    /// Whether tones may be the terminal's red, green and yellow (not with `NO_COLOR`).
    colour: bool,
}

impl<H: Hooks> Panel<H> {
    pub fn new(hooks: H, colour: bool) -> Self {
        Panel {
            hooks,
            place: Place::Overview,
            at: 0,
            scroll: 0,
            said: None,
            typing: None,
            asking: None,
            colour,
        }
    }

    fn width(cols: u16) -> usize {
        // (Always the narrow frame, one column: the arrow needs a row's lines to be a run of whole lines.)
        (cols as usize).saturating_sub(2).clamp(NARROWEST, WIDE - 1)
    }

    /// The page's lines, and each command with the lines of its row: from, to (not included).
    fn laid(&self, cols: u16) -> (Vec<Line>, Vec<(usize, usize, String)>) {
        let width = Self::width(cols);
        let lines = draw(&self.hooks, &self.place, width);
        if self.hooks.session().account.is_none() {
            return (lines, Vec::new());
        }
        let blocks = blocks(&self.hooks, &self.place);
        // (A narrow page is its title and then its blocks: the blocks are its last lines.)
        let before = lines.len().saturating_sub(lay(&blocks, width).len());
        let rows = commands(&blocks)
            .into_iter()
            .map(|(n, command)| {
                (
                    before + lay(&blocks[..n], width).len(),
                    before + lay(&blocks[..=n], width).len(),
                    command,
                )
            })
            .collect();
        (lines, rows)
    }

    fn shown_commands(&self) -> Vec<String> {
        if self.hooks.session().account.is_none() {
            return Vec::new();
        }
        commands(&blocks(&self.hooks, &self.place))
            .into_iter()
            .map(|(_, command)| command)
            .collect()
    }

    fn go(&mut self, place: Place) {
        if place != self.place {
            self.at = 0;
            self.scroll = 0;
        }
        self.place = place;
        self.at = self.at.min(self.shown_commands().len().saturating_sub(1));
    }

    /// Runs a line. A secret it asks for beyond those given is asked on the page, and the
    /// line is run again with it: `settings` asks for everything BEFORE it changes anything.
    fn run(&mut self, line: &str, given: Vec<String>) {
        let mut wanted: Option<String> = None;
        let mut next = 0;
        let mut secret = |prompt: &str| match given.get(next) {
            Some(answer) => {
                next += 1;
                Ok(answer.clone())
            }
            None => {
                wanted = Some(prompt.to_string());
                Err(String::new())
            }
        };
        let result = run_line(&mut self.hooks, line, &mut secret);
        if let Some(prompt) = wanted {
            self.said = None;
            self.asking = Some(Asking {
                line: line.to_string(),
                prompt,
                given,
                text: String::new(),
            });
            return;
        }
        match result {
            Ok(shown) => {
                self.said = shown.said.map(|said| (said, Tone::Good));
                self.go(shown.place);
            }
            Err(fault) => {
                self.said = Some((
                    fault.words(),
                    if fault.is_not_yet() {
                        Tone::Warn
                    } else {
                        Tone::Bad
                    },
                ))
            }
        }
    }

    fn back(&mut self) -> Step {
        let to = match &self.place {
            Place::Overview => return Step::Leave,
            Place::Section(..) | Place::Activity(_) => Place::Overview,
            Place::Entry(_) | Place::Staged(_) => Place::Activity(Filter::default()),
        };
        self.said = None;
        self.go(to);
        Step::Stay
    }

    /// A key. While the page is shown, every key is the page's.
    pub fn key(&mut self, key: &Key) -> Step {
        let code = key.code.as_str();
        let a_character = code.chars().count() == 1 && !key.ctrl && !key.alt;
        if let Some(asking) = self.asking.as_mut() {
            match code {
                "Esc" => {
                    self.asking = None;
                    self.said = Some(("Nothing was changed.".into(), Tone::Dim));
                }
                "Enter" => {
                    let Asking {
                        line,
                        mut given,
                        text,
                        ..
                    } = self.asking.take().expect("matched just above");
                    given.push(text);
                    self.run(&line, given);
                }
                "Backspace" => {
                    asking.text.pop();
                }
                _ if a_character => asking.text.push_str(code),
                _ => {}
            }
            return Step::Stay;
        }
        if let Some(typing) = self.typing.as_mut() {
            match code {
                "Esc" => self.typing = None,
                "Enter" => {
                    let line = self.typing.take().expect("matched just above").text;
                    self.run(line.trim(), Vec::new());
                }
                "Backspace" => {
                    typing.text.pop();
                }
                _ if a_character => typing.text.push_str(code),
                _ => {}
            }
            return Step::Stay;
        }
        let shown = self.shown_commands();
        let last = shown.len().saturating_sub(1);
        let step = |by: usize, down: bool, panel: &mut Self| {
            let moved = |from: usize| {
                if down {
                    from + by
                } else {
                    from.saturating_sub(by)
                }
            };
            if shown.is_empty() {
                panel.scroll = moved(panel.scroll);
            } else {
                panel.at = moved(panel.at).min(last);
            }
        };
        match code {
            "Esc" | "Left" => return self.back(),
            "Up" | "k" => step(1, false, self),
            "Down" | "j" | "Tab" => step(1, true, self),
            "PageUp" => step(5, false, self),
            "PageDown" => step(5, true, self),
            "Enter" => {
                let Some(command) = shown.get(self.at) else {
                    return Step::Stay;
                };
                if command == SIGN_OUT {
                    return Step::SignOut;
                }
                if to_fill(command) {
                    // (The words up to the first that is to be filled in are typed already.)
                    let fixed: Vec<&str> = command
                        .split(' ')
                        .take_while(|word| !to_fill(word))
                        .collect();
                    self.said = None;
                    self.typing = Some(Typing {
                        template: command.clone(),
                        text: format!("{} ", fixed.join(" ")),
                    });
                } else {
                    self.run(&command.clone(), Vec::new());
                }
            }
            _ => {}
        }
        Step::Stay
    }

    pub fn hint(&self) -> &'static str {
        if self.asking.is_some() {
            "type it, then Enter   Esc: nothing is changed"
        } else if self.typing.is_some() {
            "type the rest, then Enter   Esc cancel"
        } else {
            "↑↓ choose   Enter press   Esc back"
        }
    }

    fn look(&self, tone: Tone) -> (term::Color, u16) {
        let hue = |n: u8| {
            if self.colour {
                term::indexed(n)
            } else {
                term::COLOR_DEFAULT
            }
        };
        match tone {
            Tone::Plain => (term::COLOR_DEFAULT, 0),
            Tone::Bold => (term::COLOR_DEFAULT, term::style::BOLD),
            Tone::Dim => (term::COLOR_DEFAULT, term::style::DIM),
            Tone::Good => (hue(2), 0),
            Tone::Bad => (hue(1), term::style::BOLD),
            Tone::Warn => (hue(3), term::style::BOLD),
        }
    }

    /// The page, in a region of `cols` by `rows`.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
        let (lines, commands) = self.laid(cols);
        // (The last two rows are the page's own: what was said, or what is being typed.)
        let room = rows.saturating_sub(2) as usize;
        let chosen = commands.get(self.at).map(|(from, to, _)| (*from, *to));
        let top = match chosen {
            // (A row taller than the page: its end, where its command is.)
            Some((from, to)) if to - from > room => to - room,
            // (The row whole, with two lines after it where there are any.)
            Some((from, to)) => (to + 2).saturating_sub(room).min(from),
            None => self.scroll,
        }
        .min(lines.len().saturating_sub(room));
        let mut runs = Vec::new();
        let mut run = |x: usize, y: usize, text: String, tone: Tone| {
            let (fg, style) = self.look(tone);
            runs.push(term::Run {
                x: x as u16,
                y: y as u16,
                text,
                fg,
                bg: 0,
                style,
            });
        };
        for (y, line) in lines.iter().enumerate().skip(top).take(room) {
            let mut x = 2;
            for span in line {
                let text = safe(&span.text);
                let wide = text.width();
                run(x, y - top, text, span.tone);
                x += wide;
            }
            if let Some((from, to)) = chosen {
                if y == from {
                    run(0, y - top, "\u{25b8}".into(), Tone::Bold);
                } else if y > from && y < to {
                    run(0, y - top, "\u{2502}".into(), Tone::Dim);
                }
            }
        }
        let foot = rows.saturating_sub(1) as usize;
        let fit = |text: &str| cut(text, (cols as usize).saturating_sub(2)).remove(0);
        let mut cursor = None;
        if let Some(asking) = &self.asking {
            let text = fit(&format!(
                "{}{}",
                safe(&asking.prompt),
                DOT.to_string().repeat(asking.text.chars().count())
            ));
            cursor = Some(((2 + text.width()) as u16, foot as u16));
            run(2, foot, text, Tone::Bold);
        } else if let Some(typing) = &self.typing {
            run(
                2,
                foot.saturating_sub(1),
                fit(&format!("Fill in: {}", typing.template)),
                Tone::Dim,
            );
            let text = fit(&format!("$ {}", typing.text));
            cursor = Some(((2 + text.width()) as u16, foot as u16));
            run(2, foot, text, Tone::Bold);
        } else if let Some((said, tone)) = &self.said {
            run(2, foot, fit(&safe(said)), *tone);
        }
        term::Frame {
            cols,
            rows,
            runs,
            cursor,
            hits: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::dummy::{Dummy, Scenario};
    use super::*;

    fn key(code: &str) -> Key {
        Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        }
    }
    fn press<H: Hooks>(panel: &mut Panel<H>, codes: &[&str]) -> Step {
        codes
            .iter()
            .map(|code| panel.key(&key(code)))
            .last()
            .unwrap_or(Step::Stay)
    }
    fn type_in<H: Hooks>(panel: &mut Panel<H>, text: &str) {
        for c in text.chars() {
            panel.key(&key(&c.to_string()));
        }
    }
    /// The frame's rows as text.
    fn rows_of(frame: &term::Frame) -> Vec<String> {
        let mut rows = vec![String::new(); frame.rows as usize];
        let mut runs: Vec<&term::Run> = frame.runs.iter().collect();
        runs.sort_by_key(|run| (run.y, run.x));
        for run in runs {
            let row = &mut rows[run.y as usize];
            while row.width() < run.x as usize {
                row.push(' ');
            }
            row.push_str(&run.text);
        }
        rows
    }
    fn flat(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    /// The words of the rows the arrow and its bar stand at.
    fn at_the_arrow(frame: &term::Frame) -> String {
        let rows = rows_of(frame);
        let marked: Vec<u16> = frame
            .runs
            .iter()
            .filter(|run| run.x == 0)
            .map(|run| run.y)
            .collect();
        flat(
            &marked
                .iter()
                .map(|y| rows[*y as usize].chars().skip(1).collect::<String>())
                .collect::<Vec<_>>()
                .join(" "),
        )
    }
    /// Moves the arrow to the row whose command is `command`.
    fn to<H: Hooks>(panel: &mut Panel<H>, command: &str) {
        let at = panel
            .shown_commands()
            .iter()
            .position(|shown| shown == command)
            .unwrap_or_else(|| panic!("no row shows `{command}`: {:?}", panel.shown_commands()));
        panel.at = 0;
        for _ in 0..at {
            panel.key(&key("Down"));
        }
    }

    // FAULT CAUGHT: THE ARROW AT ONE ROW AND ENTER PRESSING ANOTHER. The
    // page finds a row's lines by laying out the blocks before it; one
    // line off (the title's lines not counted, a head's blank line
    // forgotten) and the person presses "Remove" on the row above the one
    // they read. For every row of every page of every scenario: the lines
    // the arrow stands at are the ones that show the command Enter runs,
    // and they are on the screen however short it is.
    // Shown failing: with the title's lines left out of where a row starts.
    #[test]
    fn the_arrow_stands_at_the_row_whose_command_enter_runs_and_it_is_on_the_screen() {
        let mut looked = 0;
        for scenario in Scenario::ALL {
            for (name, place) in super::super::places(&Dummy::new(scenario)) {
                for (cols, rows) in [(80, 500), (100, 12), (44, 9)] {
                    let mut panel = Panel::new(Dummy::new(scenario), false);
                    panel.go(place.clone());
                    for (n, command) in panel.shown_commands().into_iter().enumerate() {
                        panel.at = n;
                        let shown = at_the_arrow(&panel.frame(cols, rows));
                        // (Without the spaces: a word longer than the page is cut where the line ends.)
                        let tight = |text: &str| text.split_whitespace().collect::<String>();
                        assert!(tight(&shown).contains(&tight(&format!("$ {command}"))), "{name} ({}) at {cols}x{rows}, row {n}: the arrow is at {shown:?}, Enter runs `{command}`", scenario.name());
                        looked += 1;
                    }
                }
            }
        }
        assert!(looked > 300, "{looked}");
    }

    // FAULT CAUGHT: A SECRET ON THE SCREEN, or a press done twice. The
    // page asks for a password on its last line and runs the press again
    // with each answer: a character of the password shown, in the line
    // being typed or anywhere after; the vault changed before the last
    // answer was given (it would then be changed again on the next run);
    // Esc in the middle leaving something changed.
    // Shown failing: with the typed characters shown in place of the dots.
    #[test]
    fn a_password_is_typed_as_dots_and_nothing_changes_until_the_last_of_it_is_given() {
        let mut panel = Panel::new(Dummy::new(Scenario::Empty), false);
        let seen = |panel: &Panel<Dummy>| rows_of(&panel.frame(80, 60)).join("\n");
        assert_eq!(press(&mut panel, &["Down"; 0]), Step::Stay);
        to(&mut panel, "clpsi settings vault");
        press(&mut panel, &["Enter"]);
        let before = format!("{:?}", panel.hooks.vault());
        // Esc after the first of the two typings: nothing is changed.
        to(&mut panel, "clpsi settings vault password");
        press(&mut panel, &["Enter"]);
        type_in(&mut panel, "zebra-73");
        assert!(
            seen(&panel).contains(&DOT.to_string().repeat(8)) && !seen(&panel).contains("zebra"),
            "{}",
            seen(&panel)
        );
        press(&mut panel, &["Enter"]);
        assert_eq!(
            format!("{:?}", panel.hooks.vault()),
            before,
            "changed before the second typing"
        );
        type_in(&mut panel, "zeb");
        press(&mut panel, &["Esc"]);
        assert_eq!(format!("{:?}", panel.hooks.vault()), before);
        assert!(seen(&panel).contains("Nothing was changed.") && !seen(&panel).contains("zeb"));
        // Both typings: it is set, once, and no character of it is on the page.
        press(&mut panel, &["Enter"]);
        type_in(&mut panel, "zebra-73");
        press(&mut panel, &["Enter"]);
        type_in(&mut panel, "zebra-73");
        press(&mut panel, &["Enter"]);
        let status = panel.hooks.vault().unwrap().status;
        assert!(status.has_password && status.locked, "{status:?}");
        assert!(!seen(&panel).contains("zebra"), "{}", seen(&panel));
        // And it is the password: it unlocks.
        to(&mut panel, "clpsi settings vault unlock");
        press(&mut panel, &["Enter"]);
        type_in(&mut panel, "zebra-73");
        press(&mut panel, &["Enter"]);
        assert!(!panel.hooks.vault().unwrap().status.locked);
        assert!(
            flat(&seen(&panel)).contains(super::super::screens::WHILE_UNLOCKED),
            "{}",
            seen(&panel)
        );
    }

    // FAULT CAUGHT: THE PAGE PRESSING SOMETHING OF ITS OWN. A row with
    // something to fill in run as it stands (its "<seconds>" sent as the
    // seconds), or filled with a guess; "Sign out" done by the page under
    // a running terminal instead of handed to it; Esc leaving the page
    // from inside a section, or not leaving it from the list.
    // Shown failing: with "Sign out" run by the page like any other row.
    #[test]
    fn what_is_to_be_filled_in_is_typed_and_sign_out_is_the_terminals() {
        let mut panel = Panel::new(Dummy::new(Scenario::Typical), false);
        to(&mut panel, "clpsi settings vault");
        press(&mut panel, &["Enter"]);
        to(&mut panel, "clpsi settings vault idle <seconds>");
        press(&mut panel, &["Enter"]);
        let rows = rows_of(&panel.frame(80, 40));
        assert_eq!(rows[39].trim(), "$ clpsi settings vault idle", "{rows:?}");
        assert_eq!(panel.hooks.vault().unwrap().status.idle_seconds, 900);
        type_in(&mut panel, "300");
        press(&mut panel, &["Enter"]);
        assert_eq!(panel.hooks.vault().unwrap().status.idle_seconds, 300);

        to(&mut panel, SIGN_OUT);
        assert_eq!(press(&mut panel, &["Enter"]), Step::SignOut);
        assert!(
            panel.hooks.session().account.is_some(),
            "the page signed out by itself"
        );

        assert_eq!(press(&mut panel, &["Esc"]), Step::Stay);
        assert_eq!(panel.place, Place::Overview);
        assert_eq!(press(&mut panel, &["Esc"]), Step::Leave);
    }
}
