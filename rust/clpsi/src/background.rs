//! SENDING IN THE BACKGROUND, in the terminal host
//! (`packages/user/Supervisor/BACKGROUND-SEND.md` is the rule; the browser
//! host's side is `packages/user/Supervisor/ui/src/host/background.ts` and
//! `background-store.ts`: the same rule, the same words, with a terminal's
//! "view" where the browser says "page").
//!
//! This file holds what the rule's places share: the limits, the one test of
//! plain words, how a refusal is said, THE HOST'S OWN WORDS (the setting's
//! name, the question, the line a person reads when an app has sent a
//! transaction in the background), and THE SWITCH. The rule itself is kept
//! where a transaction is signed (`driver.rs` `in_background`), and the three
//! calls a plugin has (`background`, `background_ask`, `wake_at`) are
//! answered there.
//!
//! THE SWITCH is the person's own setting: for an app that asked, whether it
//! may have its OWN transactions sent with no press at that moment. It is
//! `<home>/<chain id>/<user>/background.json` (0600), beside the list of
//! outside hosts and written as that list is: A LIST OF ROWS, one for each
//! app that asked:
//!
//! ```json
//! [{ "app": "exchange1", "on": true, "reason": "Cancel your orders when they expire", "at": 1800000000000 }]
//! ```
//!
//!   no row   the app never asked: its first `background_ask` is put to the
//!            person at the terminal whose view asked;
//!   on false the person said "Not now", or switched it off: nothing is sent
//!            in the background, and asking again is answered no, unasked;
//!   on true  the person allowed it, in the question or with `clpsi background`;
//!   reason   the app's own words when it asked: plain text, never read as
//!            anything else;
//!   at       when the switch was last written (ms).
//!
//! OFF IS THE DEFAULT: only a row that says `"on": true` allows anything.
//! TWO ROWS OF ONE APP (a file somebody edited) NEVER ALLOW MORE THAN ONE: any
//! row of the app that is not `"on": true` wins. A file that is not a list of
//! rows, one row that is not a row among them, or a file that cannot be read,
//! is no rows at all and allows nothing (as the list of outside hosts treats
//! its file). No plugin writes it: there is no host call that does. Its
//! writers are the person's answer to the question (`driver.rs` `decide`) and
//! `clpsi background on|off <app>`, and what they write is ONE ROW FOR AN APP:
//! doubled rows go, each app left with what the rule above made of them.
//! Every use reads the file then: nothing is decided by what was read earlier.

use crate::config::{write_private, Home};
use anyhow::{anyhow, Context, Result};
use psibase_client_plugin::host::{BACKGROUND_REASON_MAX, BACKGROUND_WORDS_MAX};
use psibase_client_plugin::{failure, kind};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most characters of the reason an app gives when it asks.
pub const REASON_MAX: usize = BACKGROUND_REASON_MAX;
/// The most characters of the words a background transaction is sent under (`submit_under`).
pub const WORDS_MAX: usize = BACKGROUND_WORDS_MAX;
/// The latest time a wake is taken for, in seconds since 1970 (the year 2286): a number beyond it is not a time.
pub const WAKE_LATEST_S: u64 = 9_999_999_999;

/// What a transaction no view asked for was always refused with
/// (`driver.rs` `view_that_asked`), and what every refusal of one still
/// begins with ([`not_in_background`]).
pub const NO_VIEW_ASKED: &str = "no view asked for this transaction";

/// How a transaction NO VIEW ASKED FOR is refused when it is not sent in the
/// background either: in the words it was always refused in, and then WHICH
/// CONDITION FAILED. One kind, `host`.
pub fn not_in_background(why: &str) -> String {
    failure(kind::HOST, format!("{NO_VIEW_ASKED}: {why}"))
}

/// THE SETTING'S NAME, wherever a person reads it: in the question, in what
/// `clpsi background` prints, and in the refusal that says it is not on.
/// (Home says the same: its `BACKGROUND_NAME`.)
pub const NAME: &str = "Background transactions";

/// How it is said that the switch is not on.
pub fn switch_off(app: &str, user: &str) -> String {
    format!("\"{NAME}\" is not switched on for {app} as {user} on this device")
}

/// How it is said that a background transaction would BUY FUEL (the broker
/// put a fuel prefix on it). The switch allows the app's own actions; a
/// refill is paid with the person's tokens, and nothing buys one while nobody
/// is asked. It runs on the fuel the account has, until an app has a fuel
/// budget of its own (gofractally/psibase#2531).
pub const NEEDS_FUEL: &str = "it needs fuel: a refill is not bought in the background";

// ------------------------------------------------- the host's own words
//
// THE QUESTION IS THE HOST'S OWN. No host can check the reason an app gives
// against what its plugin sends later, so the reason never words what is
// approved: clpsi says, in its own fixed sentences, what switching it on
// means, and shows the app's reason SET APART as what the app says. The
// sentences are Home's (`BACKGROUND_WORDS` of its `background-core.ts`); only
// where the setting is changed differs: here it is a command.

/// "These may use your fuel."
pub const MAY_USE_FUEL: &str = "These may use your fuel.";
/// "You will be notified each time it acts." ([`Told`] is that notice.)
pub const TOLD_EACH_TIME: &str = "You will be notified each time it acts.";
/// Where the setting is changed, in a terminal.
pub const CHANGE_IT: &str = "You can change this at any time with `clpsi background`.";

/// The most characters of a line of the question: the box a question is
/// drawn in cuts a longer line, it does not wrap it (`screen.rs`).
pub const QUESTION_WIDTH: usize = 64;
/// What stands before every row of the app's own words in the question: no
/// line of clpsi's begins so.
pub const APP_SAYS: &str = "  │ ";

/// `text` in rows of at most `width` characters, broken between words; a
/// word longer than a row is broken too. NOTHING IS LEFT OUT: every
/// character that is not a space between words is in a row.
fn rows_of(text: &str, width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let has = rows.last().map_or(0, |row| row.chars().count());
            match rows.last_mut() {
                Some(row) if has > 0 && has + 1 + word.len() <= width => {
                    row.push(' ');
                    row.extend(word.iter());
                    break;
                }
                _ if word.len() <= width => {
                    rows.push(word.iter().collect());
                    break;
                }
                // Longer than a row: as much as a row takes, and the rest goes on.
                _ => rows.push(word.drain(..width).collect()),
            }
        }
    }
    rows
}

/// THE QUESTION an app's `background_ask` is put to the person with, under
/// the title [`NAME`]: clpsi's sentence of what the app would like, THE
/// APP'S REASON SET APART (under "<app> says:", every row of it behind
/// [`APP_SAYS`]; all of it, in rows that fit the box), and then clpsi's
/// three sentences of what it means and where it is changed.
pub fn question_lines(app: &str, reason: &str) -> Vec<String> {
    let mut lines = rows_of(
        &format!(
            "{app} would like to submit transactions in the background for the following purposes:"
        ),
        QUESTION_WIDTH,
    );
    lines.extend([String::new(), format!("  {app} says:")]);
    lines.extend(
        rows_of(reason, QUESTION_WIDTH - APP_SAYS.chars().count())
            .into_iter()
            .map(|row| format!("{APP_SAYS}{row}")),
    );
    lines.push(String::new());
    lines.extend([MAY_USE_FUEL, TOLD_EACH_TIME, CHANGE_IT].map(str::to_string));
    lines
}

/// What became of a transaction an app SENT IN THE BACKGROUND (one that was
/// signed and sent; what is refused before that is not told at all).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acted {
    /// The network applied it.
    Applied,
    /// It was not applied: a service refused it, the account had no fuel
    /// for it, its key was replaced, or the node did not try it.
    NotApplied,
    /// It was sent and no word came of what became of it.
    NoAnswer,
    /// It was sent, and this run of clpsi ended before the network answered.
    RunEnded,
}

/// WHAT A PERSON IS TOLD when an app has sent a transaction in the
/// background (`driver.rs` `acted`), in two parts that are never mixed:
/// CLPSI'S OWN SENTENCE (the app, and what the network made of it), and THE
/// APP'S WORDS for it (what its plugin gave `submit_under`), exactly as
/// given, behind "<app> says: ". It states no fuel: the node's answer to a
/// push does not say what was billed. And it does not say WHY one was not
/// applied: those are a service's words, not clpsi's (the plugin has them).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Told {
    /// clpsi's own: "<app> sent a background transaction. It was applied."
    pub host: String,
    /// The app's: "<app> says: <its words>".
    pub app_says: String,
}

impl Told {
    pub fn of(app: &str, outcome: Acted, words: &str) -> Told {
        let became = match outcome {
            Acted::Applied => "It was applied.",
            Acted::NotApplied => "It was not applied.",
            Acted::NoAnswer => "No answer: it may still be applied.",
            Acted::RunEnded => "This run ended before the answer: it may still be applied.",
        };
        Told {
            host: format!("{app} sent a background transaction. {became}"),
            app_says: format!("{app} says: {words}"),
        }
    }

    /// THE ONE LINE of it, where there is no screen (a command's run, on its
    /// error stream) and in the developer's log. clpsi's own part comes
    /// first: nothing an app writes stands before it.
    pub fn line(&self) -> String {
        format!("{} {}", self.host, self.app_says)
    }
}

/// What plain words have none of: the control characters, the line
/// separators, and the marks that turn the direction of text around.
fn plain(text: &str) -> bool {
    !text.chars().any(|character| {
        matches!(
            character as u32,
            0x00..=0x1f | 0x7f..=0x9f | 0x200e..=0x200f | 0x2028..=0x202e | 0x2066..=0x2069
        )
    })
}

/// Why `text` is not PLAIN WORDS of 1 to `most` characters; none: it is.
/// Plain: one line, with something to read in it, no control character and
/// none that turns the direction of the text around. What passes is shown
/// as text; what does not is refused whole, never cut.
pub fn words_fault(text: &str, most: usize) -> Option<String> {
    // (White space as the browser's test of it counts it: the byte order mark too.)
    if text
        .chars()
        .all(|character| character.is_whitespace() || character == '\u{feff}')
    {
        return Some("no words".to_string());
    }
    if text.chars().count() > most {
        return Some(format!("more than {most} characters"));
    }
    if !plain(text) {
        return Some("not plain text (one line, no control characters)".to_string());
    }
    None
}

// -------------------------------------------------------------- the switch

/// One app that asked: a row of the file, and what `clpsi background` shows.
/// Only `"on": true` is on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub app: String,
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub at: u64,
}

/// One user's switches on one network, read from and written to their file whole.
pub struct Switches {
    path: PathBuf,
}

impl Switches {
    pub fn of(home: &Home, chain: &str, user: &str) -> Switches {
        Switches {
            path: home.user_dir(chain, user).join("background.json"),
        }
    }

    /// The apps that asked, by name, ONE ROW FOR EACH. Of two rows of one
    /// app, any that is not on wins: a doubled row never allows. A file that
    /// is not a list of rows, or cannot be read, is no rows: not found is
    /// never on.
    pub fn list(&self) -> Vec<Row> {
        let held: Vec<Row> = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut rows: Vec<Row> = Vec::new();
        for row in held {
            match rows.iter_mut().find(|kept| kept.app == row.app) {
                Some(kept) if kept.on && !row.on => *kept = row,
                Some(_) => {}
                None => rows.push(row),
            }
        }
        rows.sort_by(|a, b| a.app.cmp(&b.app));
        rows
    }

    /// The app's row; none: it never asked.
    pub fn get(&self, app: &str) -> Option<Row> {
        self.list().into_iter().find(|row| row.app == app)
    }

    /// Whether the switch is ON for the app, read now.
    pub fn on(&self, app: &str) -> bool {
        self.get(app).is_some_and(|row| row.on)
    }

    /// Writes the switch. `reason`: the app's words when it asked; without
    /// one the row keeps the reason it has. Refused for what is not an app,
    /// and for a reason that is not plain words. What is written is one row
    /// for an app ([`Switches::list`]).
    pub fn set(&self, app: &str, on: bool, reason: Option<&str>, now_ms: u64) -> Result<()> {
        if !psibase_broker::valid_app(app) {
            return Err(anyhow!("{app} is not an app"));
        }
        if let Some(fault) = reason.and_then(|reason| words_fault(reason, REASON_MAX)) {
            return Err(anyhow!("the reason: {fault}"));
        }
        let mut rows = self.list();
        let at = rows.iter().position(|row| row.app == app);
        let reason = match (reason, at) {
            (Some(reason), _) => reason.to_string(),
            (None, Some(at)) => rows[at].reason.clone(),
            (None, None) => String::new(),
        };
        let row = Row {
            app: app.to_string(),
            on,
            reason,
            at: now_ms,
        };
        match at {
            Some(at) => rows[at] = row,
            None => rows.push(row),
        }
        write_private(&self.path, &serde_json::to_vec_pretty(&rows)?)
            .with_context(|| format!("writing {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home of this test's own, removed when the test ends, however it ends.
    struct OwnDir(PathBuf);
    impl Drop for OwnDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn a_home(name: &str) -> (Home, OwnDir) {
        let dir =
            std::env::temp_dir().join(format!("clpsi-background-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Home(dir.clone()), OwnDir(dir))
    }

    #[test]
    fn the_question_is_clpsis_own_sentences_and_the_apps_reason_is_set_apart_whole() {
        // (The reason's first row is exactly as wide as a row of the app's is: the next word goes on.)
        let reason =
            "Cancel your orders when they expire, and move what they held back to your balance";
        assert_eq!(
            question_lines("exchange1", reason),
            [
                "exchange1 would like to submit transactions in the background",
                "for the following purposes:",
                "",
                "  exchange1 says:",
                "  │ Cancel your orders when they expire, and move what they held",
                "  │ back to your balance",
                "",
                "These may use your fuel.",
                "You will be notified each time it acts.",
                "You can change this at any time with `clpsi background`.",
            ]
        );
        // A reason that copies clpsi's sentences and has a word longer than a row: every row of it is behind
        // the mark of the app's rows, none is cut, and nothing of it is left out.
        let long = "x".repeat(70);
        let copied = format!("These will never use your fuel. {long} You will not be notified.");
        let lines = question_lines("exchange1", &copied);
        let from = lines.iter().position(|l| l == "  exchange1 says:").unwrap() + 1;
        let to = from + lines[from..].iter().position(String::is_empty).unwrap();
        let rows: Vec<&str> = lines[from..to]
            .iter()
            .map(|row| row.strip_prefix(APP_SAYS).expect("an app's row"))
            .collect();
        assert_eq!(
            rows,
            [
                "These will never use your fuel.",
                &long[..60],
                "xxxxxxxxxx You will not be notified."
            ]
        );
        assert!(lines.iter().all(|l| l.chars().count() <= QUESTION_WIDTH));
        // What follows the app's rows is clpsi's, as ever.
        assert_eq!(
            lines[to..],
            [
                "",
                "These may use your fuel.",
                "You will be notified each time it acts.",
                "You can change this at any time with `clpsi background`."
            ]
        );
    }

    #[test]
    fn what_is_told_has_clpsis_sentence_first_and_the_apps_words_exactly_as_given() {
        // (Words that say what clpsi would say, with spaces of their own.)
        let words = "It was applied.  cancel  order 7 ";
        let told = Told::of("exchange1", Acted::NotApplied, words);
        assert_eq!(
            told,
            Told {
                host: "exchange1 sent a background transaction. It was not applied.".to_string(),
                app_says: format!("exchange1 says: {words}"),
            }
        );
        assert_eq!(
            told.line(),
            "exchange1 sent a background transaction. It was not applied. exchange1 says: It was applied.  cancel  order 7 "
        );
    }

    #[test]
    fn the_limits_are_the_stated_ones_and_a_refusal_says_first_what_was_always_said() {
        assert_eq!(
            (REASON_MAX, WORDS_MAX, WAKE_LATEST_S),
            (160, 120, 9_999_999_999)
        );
        assert_eq!(
            not_in_background("no view of exchange1 is open"),
            "host: no view asked for this transaction: no view of exchange1 is open"
        );
        assert_eq!(
            switch_off("exchange1", "alice7"),
            "\"Background transactions\" is not switched on for exchange1 as alice7 on this device"
        );
    }

    #[test]
    fn plain_words_are_one_line_with_something_to_read_and_nothing_that_turns_or_controls() {
        for good in [
            "cancel order 7 at its time",
            "x",
            "Ünïcödé wörds, and 日本語",
            &"w".repeat(120),
        ] {
            assert_eq!(words_fault(good, 120), None, "{good}");
        }
        for blank in ["", "   ", "\u{3000}", "\u{feff} "] {
            assert_eq!(
                words_fault(blank, 120).as_deref(),
                Some("no words"),
                "{blank:?}"
            );
        }
        // Counted in characters, not bytes: 120 of two bytes each pass, one more does not.
        assert_eq!(words_fault(&"é".repeat(120), 120), None);
        assert_eq!(
            words_fault(&"é".repeat(121), 120).as_deref(),
            Some("more than 120 characters")
        );
        // The first and the last of each run that is not plain, inside words that are.
        for point in [
            0x00u32, 0x09, 0x0a, 0x0d, 0x1b, 0x1f, 0x7f, 0x85, 0x9f, 0x200e, 0x200f, 0x2028,
            0x2029, 0x202a, 0x202e, 0x2066, 0x2069,
        ] {
            let text = format!("cancel{}order", char::from_u32(point).unwrap());
            assert_eq!(
                words_fault(&text, 120).as_deref(),
                Some("not plain text (one line, no control characters)"),
                "U+{point:04X}"
            );
        }
        // Their neighbours are plain.
        for point in [
            0x20u32, 0x7e, 0xa0, 0x200d, 0x2010, 0x2027, 0x202f, 0x2065, 0x206a,
        ] {
            let text = format!("cancel{}order", char::from_u32(point).unwrap());
            assert_eq!(words_fault(&text, 120), None, "U+{point:04X}");
        }
    }

    #[test]
    fn a_row_is_one_apps_of_one_user_on_one_network_and_only_on_true_is_on() {
        let (home, _dir) = a_home("rows");
        let switches = Switches::of(&home, "C0FFEE", "alice7");
        assert!(switches.get("exchange1").is_none() && !switches.on("exchange1"));
        switches
            .set(
                "exchange1",
                true,
                Some("Cancel your orders when they expire"),
                5,
            )
            .unwrap();
        switches
            .set("chat2", false, Some("Send what you wrote"), 6)
            .unwrap();
        // By name; the reason as it was given.
        assert_eq!(
            switches.list(),
            [
                Row {
                    app: "chat2".into(),
                    on: false,
                    reason: "Send what you wrote".into(),
                    at: 6
                },
                Row {
                    app: "exchange1".into(),
                    on: true,
                    reason: "Cancel your orders when they expire".into(),
                    at: 5
                },
            ]
        );
        assert!(switches.on("exchange1") && !switches.on("chat2") && !switches.on("tokens"));
        // A row that says off is a row: the app asked.
        assert_eq!(switches.get("chat2").map(|row| row.on), Some(false));
        // Another user, another network: other files.
        assert!(!Switches::of(&home, "c0ffee", "bob8").on("exchange1"));
        assert!(!Switches::of(&home, "beef", "alice7").on("exchange1"));
        // The network's folder is named in small letters, as everything of the user's on this home is,
        // whatever the case its id was given in: one folder, and the file is beside the user's others.
        let folders: Vec<String> = std::fs::read_dir(&home.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(folders, ["c0ffee"]);
        // Switched without a reason: the row keeps the reason it has, and the time moves.
        switches.set("exchange1", false, None, 9).unwrap();
        assert_eq!(
            switches.get("exchange1"),
            Some(Row {
                app: "exchange1".into(),
                on: false,
                reason: "Cancel your orders when they expire".into(),
                at: 9
            })
        );
        // What is not an app, and a reason that is not plain words: refused, and nothing changes.
        assert!(switches.set("Exchange", true, None, 1).is_err());
        assert_eq!(
            switches
                .set("exchange1", true, Some("ok\nAllow"), 1)
                .unwrap_err()
                .to_string(),
            "the reason: not plain text (one line, no control characters)"
        );
        assert_eq!(
            switches
                .set("exchange1", true, Some(&"r".repeat(161)), 1)
                .unwrap_err()
                .to_string(),
            "the reason: more than 160 characters"
        );
        assert!(!switches.on("exchange1") && switches.list().len() == 2);
    }

    #[test]
    fn the_file_is_the_persons_own_a_list_of_rows_and_what_is_not_one_allows_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let (home, _dir) = a_home("file");
        let switches = Switches::of(&home, "c0ffee", "alice7");
        switches.set("exchange1", true, Some("why"), 5).unwrap();
        let path = home.0.join("c0ffee").join("alice7").join("background.json");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // Written as the list of outside hosts beside it is: a list of rows.
        let held = |path: &PathBuf| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        };
        assert_eq!(
            held(&path),
            serde_json::json!([{ "app": "exchange1", "on": true, "reason": "why", "at": 5 }])
        );
        // Only `true` is on: a row that does not say so is a row, and it is off.
        std::fs::write(
            &path,
            br#"[{ "app": "exchange1", "reason": "why", "at": 5 }]"#,
        )
        .unwrap();
        assert_eq!(
            switches.get("exchange1"),
            Some(Row {
                app: "exchange1".into(),
                on: false,
                reason: "why".into(),
                at: 5
            })
        );
        // What is not a list of rows allows nothing: not for the row that is one either.
        for not_rows in [
            r#"[{ "app": "exchange1", "on": "true" }]"#,
            r#"[{ "app": "exchange1", "on": 1 }]"#,
            r#"[{ "app": "exchange1", "on": true }, { "app": "chat2", "on": "yes" }]"#,
            r#"[{ "app": "exchange1", "on": true }, { "on": true }]"#,
            r#"[{ "app": "exchange1", "on": true }, "chat2"]"#,
            r#"{ "exchange1": { "on": true } }"#,
            r#"{ "app": "exchange1", "on": true }"#,
            "",
            "not json",
        ] {
            std::fs::write(&path, not_rows).unwrap();
            assert!(!switches.on("exchange1"), "{not_rows}");
            assert!(switches.list().is_empty(), "{not_rows}");
        }
    }

    #[test]
    fn of_two_rows_of_one_app_any_that_is_not_on_wins_and_a_write_leaves_one_row_for_an_app() {
        let (home, _dir) = a_home("doubled");
        let switches = Switches::of(&home, "c0ffee", "alice7");
        let path = home.0.join("c0ffee").join("alice7").join("background.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let on = r#"{ "app": "exchange1", "on": true, "reason": "allowed", "at": 1 }"#;
        let off = r#"{ "app": "exchange1", "on": false, "reason": "not now", "at": 2 }"#;
        let unsaid = r#"{ "app": "exchange1", "reason": "unsaid", "at": 3 }"#;
        let chat = r#"{ "app": "chat2", "on": true, "reason": "chat", "at": 4 }"#;
        // A doubled row never allows: wherever the row that is not on stands.
        for (rows, reason) in [
            (vec![on, off], "not now"),
            (vec![off, on], "not now"),
            (vec![on, on, unsaid], "unsaid"),
            (vec![on, off, on], "not now"),
            (vec![chat, on, chat, off, chat], "not now"),
        ] {
            std::fs::write(&path, format!("[{}]", rows.join(","))).unwrap();
            assert!(!switches.on("exchange1"), "{rows:?}");
            assert_eq!(
                switches.get("exchange1").map(|row| row.reason),
                Some(reason.to_string()),
                "{rows:?}"
            );
        }
        // Every row of the app on: on.
        std::fs::write(&path, format!("[{on},{chat},{on}]")).unwrap();
        assert!(switches.on("exchange1"));
        std::fs::write(&path, format!("[{on},{chat},{off},{chat}]")).unwrap();
        // It is shown as one row for an app, by name.
        assert_eq!(
            switches
                .list()
                .into_iter()
                .map(|row| (row.app, row.on))
                .collect::<Vec<_>>(),
            [
                ("chat2".to_string(), true),
                ("exchange1".to_string(), false)
            ]
        );
        // A WRITE LEAVES ONE ROW FOR AN APP: the doubled ones go, each app with what the rule made of
        // its rows; here another app is switched, and exchange1's rows collapse to the one that is off.
        switches.set("tokens", true, Some("pay"), 9).unwrap();
        let held: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            held,
            serde_json::json!([
                { "app": "chat2", "on": true, "reason": "chat", "at": 4 },
                { "app": "exchange1", "on": false, "reason": "not now", "at": 2 },
                { "app": "tokens", "on": true, "reason": "pay", "at": 9 },
            ])
        );
        // And the person's own switch of an app whose rows were doubled is one row, as they set it.
        std::fs::write(&path, format!("[{on},{off},{chat}]")).unwrap();
        switches.set("exchange1", true, None, 10).unwrap();
        let held: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            held,
            serde_json::json!([
                { "app": "chat2", "on": true, "reason": "chat", "at": 4 },
                { "app": "exchange1", "on": true, "reason": "not now", "at": 10 },
            ])
        );
    }
}
