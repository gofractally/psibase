//! An app's badge: how many things wait for the person in the app, and what
//! the app would tell them now.
//!
//! Home shows the person's apps as icons. An icon carries a count that
//! follows the app by itself, Home raises each app's notices as the
//! device's own, and lists them by the account's name. What an app's icon
//! says is the app's own to say, so Home asks each app's client plugin, in
//! ONE form that is the same for every app, and reads nothing that is one
//! app's alone:
//!
//! ```text
//! badge() -> Badge { count, notices: [Notice { id, title, text, path, at }] }
//! badge_changed(badge: Badge)        an event, to the app's views
//! ```
//!
//! This is a CONVENTION, optional for a plugin, like [`crate::card`]: the
//! plugin declares `fn badge() -> Badge;` in its own interface and
//! `fn badge_changed(badge: Badge);` in its events interface (the one
//! named `<service>.events`), with this module's [`Badge`]. A plugin that
//! has none answers the call with an error (an unknown method), and its
//! app has no badge.
//!
//! - `count`: how many things wait for the person in this app, for the
//!   account that is signed in. 0: no badge.
//! - `notices`: at most [`NOTICES_MAX`], newest first: what the app would
//!   tell the person now. `title` and `text` are plain text (never markup),
//!   each at most [`LINE_MAX`] characters (Unicode scalar values). `path`
//!   is a place inside the app's own address that a press opens
//!   ([`path_allowed`]).
//! - `id`: the app's own order of its notices for that account on that
//!   chain: a later notice has a greater id. It is made from the data
//!   itself (the block and the place of a chain event; for an app whose
//!   data is sealed files and not chain rows, from what the item itself
//!   carries), so it is the same on every device and after the plugin is
//!   started again. NEVER from the device's clock, and never from a counter
//!   kept on the device.
//!   THE ONE EXCEPTION is an item that is not on the chain and whose
//!   author's time is LATER than the moment this device first saw it (a
//!   time no clock had reached then). For such an item the plugin takes the
//!   moment it first saw it in place of the author's word, for the id and
//!   for `at` alike, and KEEPS that moment in its saved state, so that it
//!   is the same after the plugin is started again. It is not the same on
//!   two devices; an item whose author told the truth still has its
//!   author's time on every device. (The case it is for: a letter in Mail
//!   dated ahead would otherwise stay the newest notice for ever.) No other
//!   use of the device's clock is allowed, and a plugin does not make up a
//!   second exception of its own.
//! - `at`: the time, in seconds, of what the notice is about: the block
//!   time of the chain event, or for data that is not on the chain the time
//!   the item carries. Never the device's clock, never "when the plugin
//!   heard". Whether an `at` is a block's time or its author's word (for
//!   items that are not on the chain) is the plugin's business: the reader
//!   treats both alike. It HOLDS BACK a notice whose `at` is later than the
//!   `notAfter` its caller passes (the time of the newest block that caller
//!   knows), until the chain's time has reached it: till then the notice is
//!   not shown and not announced, and the rest of the badge stands. A
//!   plugin that can know the chain's time leaves an item from the future
//!   out of its notices itself, and makes no id from a time later than
//!   that, since it keeps only its eight newest by id.
//! - `badge_changed` carries the WHOLE new value, and is raised only when
//!   the value differs from what was last said for the signed-in account.
//!
//! There is no member that says "there is more", no timer, and nothing here
//! starts a subscription: a plugin says its badge from what it follows
//! already.
//!
//! THE PLUGIN'S SIDE is a value and two calls. `me` is the account the
//! value is OF: [`crate::host::user`] as it was when the plugin began to
//! read what it made the value from.
//!
//! ```ignore
//! // The value as it is now: titles and texts cut, the newest kept.
//! let value = Badge::of(waiting, notices)?;
//! // The method `badge`: answered to the app's own view, and to nobody else.
//! badge::answer(&me, value)
//! // Whenever what the plugin holds changed: the event goes out only on a difference.
//! badge::say(&me, &value);
//! ```
//!
//! RIGHT AFTER THE ACCOUNT CHANGED a plugin still holds the value of the
//! account before: [`answer`] fails ("not the one signed in") and [`say`]
//! says nothing, until the plugin has read the new account's data and calls
//! [`say`] with it. The reader takes that failure for "no badge yet": it
//! keeps listening, and the `badge_changed` that follows is the account's
//! first value there.
//!
//! THE READER is `readBadge` of the pages' library
//! (`packages/user/CommonApi/common/packages/common-lib/src/badge.ts`). It
//! trusts nothing a plugin says: it holds the same limits and the same rule
//! for a path, and what it refuses it refuses WHOLE: the app then has no
//! badge. What [`Badge::of`] builds is that form. (A notice's time is the
//! plugin's to say rightly: one that has not come is not refused, it is
//! held back, as `at` says above.)

use crate::{Error, Result};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

/// The method's name: no arguments, the result a [`Badge`].
pub const METHOD: &str = "badge";

/// The event's name: `badge_changed(badge: Badge)`, to the app's views.
pub const CHANGED: &str = "badge_changed";

/// How many notices a badge carries, at most.
pub const NOTICES_MAX: usize = 8;

/// How long a notice's title is, and its text, at most: in Unicode scalar
/// values.
pub const LINE_MAX: usize = 80;

/// How long a notice's path is, at most: in bytes.
pub const PATH_MAX: usize = 256;

/// An app's badge: how many things wait for the person, and what the app
/// would tell them now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Badge {
    /// How many things wait for the person in this app, for the account
    /// that is signed in. 0: no badge.
    pub count: u32,
    /// What the app would tell the person now: at most [`NOTICES_MAX`],
    /// newest first.
    pub notices: Vec<Notice>,
}

/// One thing an app would tell the person now.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Notice {
    /// The app's own order of its notices for the account on the chain: a
    /// later notice has a greater id. Made from the data itself, never from
    /// the device's clock or a counter kept on the device (but for the one
    /// exception in this module's words: an item dated later than it was
    /// first seen).
    pub id: u64,
    /// Plain text, at most [`LINE_MAX`] characters.
    pub title: String,
    /// Plain text, at most [`LINE_MAX`] characters.
    pub text: String,
    /// The place inside the app's own address that a press opens
    /// ([`path_allowed`]); empty: the app's front.
    pub path: String,
    /// The time, in seconds, of what the notice is about: the block's, or
    /// the time the item carries. Never the device's clock (but for the
    /// same one exception as `id`).
    pub at: u32,
}

/// Whether `path` is a place inside an app's own address: empty (the app's
/// front), or beginning with ONE `/`, with no `\` anywhere and no control
/// character (U+0000 to U+001F, U+007F to U+009F), and at most [`PATH_MAX`]
/// bytes.
///
/// A press opens the path against the app's address. `https://x`, `//x` and
/// `/\x` would each take the press out of the app (a browser reads `\` as
/// `/`, and drops a tab or a line end before it reads the rest), so none of
/// them is a path. The reader holds the same rule (`pathAllowed`): keep the
/// two the same.
pub fn path_allowed(path: &str) -> bool {
    if path.is_empty() {
        return true;
    }
    let mut characters = path.chars();
    path.len() <= PATH_MAX
        && characters.next() == Some('/')
        && characters.next() != Some('/')
        && !path
            .chars()
            .any(|c| c == '\\' || matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}'))
}

/// At most [`LINE_MAX`] characters of `line`: what is over is cut, between
/// two characters.
fn cut(line: &mut String) {
    if let Some((end, _)) = line.char_indices().nth(LINE_MAX) {
        line.truncate(end);
    }
}

impl Badge {
    /// The badge of `count` things waiting and of `notices`, in the form a
    /// reader takes: every title and text CUT to [`LINE_MAX`] characters,
    /// and the [`NOTICES_MAX`] newest kept (the greatest ids), newest
    /// first.
    ///
    /// REFUSED, and not cut or left out: a notice whose path is not a place
    /// inside the app ([`path_allowed`]), and two notices of one id. Both
    /// are looked for among all the notices given, also those that would
    /// not have been kept: a plugin that makes one is told the first time.
    pub fn of(count: u32, notices: impl IntoIterator<Item = Notice>) -> Result<Badge> {
        let mut notices: Vec<Notice> = notices.into_iter().collect();
        for notice in &mut notices {
            if !path_allowed(&notice.path) {
                return Err(Error::new(format!(
                    "badge: the path of notice {} is not a place inside the app",
                    notice.id
                )));
            }
            cut(&mut notice.title);
            cut(&mut notice.text);
        }
        notices.sort_by(|a, b| b.id.cmp(&a.id));
        if let Some(pair) = notices.windows(2).find(|pair| pair[0].id == pair[1].id) {
            return Err(Error::new(format!(
                "badge: two notices have the id {}",
                pair[0].id
            )));
        }
        notices.truncate(NOTICES_MAX);
        Ok(Badge { count, notices })
    }
}

/// Whether the task that runs is serving the caller a badge is for: the
/// app's OWN view (the caller is a view, and the app whose view started
/// the chain of requests is the plugin's own service). Not the landing
/// page, not another app's plugin, not another app's view.
#[inline]
pub fn for_this_caller() -> bool {
    crate::envelope::is_view(&crate::host::sender())
        && crate::host::origin() == crate::host::service()
}

thread_local! {
    /// What was last said, and to which account: the keeper. None: nothing
    /// was said yet.
    static SAID: RefCell<Option<(String, Badge)>> = const { RefCell::new(None) };
}

/// Whether `now` is what `account` was last told.
fn told(account: &str, now: &Badge) -> bool {
    SAID.with(|said| {
        said.borrow()
            .as_ref()
            .is_some_and(|(to, last)| to == account && last == now)
    })
}

/// Whether `account` was told anything yet.
fn told_anything(account: &str) -> bool {
    SAID.with(|said| said.borrow().as_ref().is_some_and(|(to, _)| to == account))
}

fn keep(account: &str, now: &Badge) {
    SAID.with(|said| *said.borrow_mut() = Some((account.to_string(), now.clone())));
}

/// The badge of `account` as it is NOW: the one call a plugin makes
/// whenever what it holds may have changed. `badge_changed` is raised to
/// the app's views, with the whole value, ONLY when it differs from what
/// that account was last told (by this, or by [`answer`]). Whether it was
/// raised.
///
/// NEVER TO ANOTHER ACCOUNT: `account` is whom the value is of, and
/// nothing is raised (and nothing kept) unless it is the account signed in
/// now. What an account was told is forgotten when another is told: the
/// first value of an account is always said.
///
/// It reads no clock and starts nothing.
#[inline]
pub fn say(account: &str, now: &Badge) -> bool {
    if account != crate::host::user() || told(account, now) {
        return false;
    }
    keep(account, now);
    crate::rt::notify(
        crate::envelope::VIEWS,
        CHANGED,
        psio::to_pssz(&(now.clone(),)),
    );
    true
}

/// What a plugin's method `badge` returns: `now`, the badge of `account`
/// as it is, ONLY to the app's own view ([`for_this_caller`]) and only
/// while `account` is the account signed in. Anybody else is answered with
/// a failure.
///
/// The answer is something said: [`say`] raises nothing for the same value
/// afterwards. If the views were told another value before (the plugin
/// answers before it called [`say`] for a change), `badge_changed` is
/// raised with this one too, so that every view that follows the event
/// holds what was last said. The first thing an account is told raises
/// nothing: no view holds anything else.
#[inline]
pub fn answer(account: &str, now: Badge) -> Result<Badge> {
    if !for_this_caller() {
        return Err(Error::new(
            "badge: an app's badge is answered to its own view",
        ));
    }
    if account != crate::host::user() {
        return Err(Error::new(
            "badge: the account this badge is of is not the one signed in",
        ));
    }
    if told_anything(account) {
        say(account, &now);
    } else {
        keep(account, &now);
    }
    Ok(now)
}

/// Nothing was said to anybody: a module as new ([`crate::rt::testing::reset`]).
#[cfg(any(not(target_arch = "wasm32"), feature = "test-host"))]
pub(crate) fn forget() {
    SAID.with(|said| *said.borrow_mut() = None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u64, path: &str) -> Notice {
        Notice {
            id,
            title: format!("title {id}"),
            text: format!("text {id}"),
            path: path.to_string(),
            at: 1_800_000_000,
        }
    }

    /// A path and whether it is a place inside the app. The same rows as
    /// the reader's test (common-lib `test/badge.test.mjs`).
    fn paths() -> Vec<(String, bool)> {
        let long = |bytes: usize| format!("/{}", "a".repeat(bytes - 1));
        // "€" is three bytes: 1 + 85 * 3 = 256 bytes, in 86 characters.
        let wide = format!("/{}", "€".repeat(85));
        vec![
            ("".into(), true),
            ("/".into(), true),
            ("/chat/7".into(), true),
            ("/a//b".into(), true),
            ("/?thread=7#last".into(), true),
            ("/a b".into(), true),
            ("/a~b".into(), true),
            ("/a\u{a0}b".into(), true),
            (long(PATH_MAX), true),
            (wide.clone(), true),
            // Not under the app's address at all.
            ("chat/7".into(), false),
            ("?thread=7".into(), false),
            ("https://x".into(), false),
            // Another host, to a browser.
            ("//x".into(), false),
            ("/\\x".into(), false),
            // A backslash anywhere.
            ("/a\\b".into(), false),
            // A control character.
            ("/a\u{0}b".into(), false),
            ("/\t/x".into(), false),
            ("/a\nb".into(), false),
            ("/a\u{1f}b".into(), false),
            ("/a\u{7f}b".into(), false),
            ("/a\u{80}b".into(), false),
            ("/a\u{9f}b".into(), false),
            // One byte too long: in plain letters, and in wider characters
            // (257 bytes, in 87 characters).
            (long(PATH_MAX + 1), false),
            (format!("{wide}a"), false),
        ]
    }

    #[test]
    fn a_path_is_the_apps_front_or_a_place_under_one_slash() {
        let wrong: Vec<(String, bool)> = paths()
            .into_iter()
            .filter(|(path, allowed)| path_allowed(path) != *allowed)
            .collect();
        assert_eq!(wrong, [], "paths the rule takes for what they are not");
    }

    #[test]
    fn the_builder_refuses_a_notice_whose_path_is_not_a_place_inside_the_app() {
        let wrong: Vec<(String, bool)> = paths()
            .into_iter()
            .filter(|(path, allowed)| Badge::of(1, [notice(1, path)]).is_ok() != *allowed)
            .collect();
        assert_eq!(wrong, [], "paths the builder takes for what they are not");
        // It is an error that names the notice, not a cut: nothing is built.
        let refused = Badge::of(2, [notice(4, "/chat/4"), notice(5, "//x")]).unwrap_err();
        assert_eq!(
            refused.message(),
            "badge: the path of notice 5 is not a place inside the app"
        );
        // Also where the notice is older than the eight that are kept.
        let mut many: Vec<Notice> = (2..=10).map(|id| notice(id, "/ok")).collect();
        many.push(notice(1, "https://x"));
        assert!(Badge::of(10, many).is_err());
    }

    #[test]
    fn the_builder_cuts_a_title_and_a_text_to_eighty_characters_and_never_inside_one() {
        // A line as it is given, and what is kept of it.
        let lines = [
            // Three bytes each: the eightieth byte is inside a character.
            (
                format!("a{}", "€".repeat(90)),
                format!("a{}", "€".repeat(79)),
            ),
            // Outside the BMP: four bytes each, and two UTF-16 units.
            ("𝄞".repeat(81), "𝄞".repeat(80)),
            // Eighty characters of two bytes each: not over, so as given.
            ("é".repeat(LINE_MAX), "é".repeat(LINE_MAX)),
        ];
        let mut wrong: Vec<(&str, String)> = Vec::new();
        for (given, kept) in &lines {
            let built = Badge::of(
                1,
                [Notice {
                    title: given.clone(),
                    text: given.clone(),
                    ..notice(1, "")
                }],
            )
            .unwrap();
            let got = &built.notices[0];
            if &got.title != kept {
                wrong.push(("title", got.title.clone()));
            }
            if &got.text != kept {
                wrong.push(("text", got.text.clone()));
            }
        }
        assert_eq!(wrong, [], "lines cut to what they should not be");
    }

    #[test]
    fn the_builder_keeps_the_eight_newest_newest_first_and_the_count_as_given() {
        let given = [3u64, 9, 1, 10, 5, 7, 2, 8, 6, 4].map(|id| notice(id, "/n"));
        let built = Badge::of(12, given).unwrap();
        assert_eq!(
            built.notices.iter().map(|n| n.id).collect::<Vec<_>>(),
            [10, 9, 8, 7, 6, 5, 4, 3]
        );
        assert_eq!(built.count, 12);
        // No notices is a badge too: a count alone.
        assert_eq!(
            Badge::of(3, []).unwrap(),
            Badge {
                count: 3,
                notices: vec![]
            }
        );
    }

    #[test]
    fn the_builder_refuses_two_notices_of_one_id() {
        let refused =
            Badge::of(3, [notice(5, "/a"), notice(7, "/b"), notice(5, "/c")]).unwrap_err();
        assert_eq!(refused.message(), "badge: two notices have the id 5");
        // Also where both are older than the eight that are kept.
        let mut many: Vec<Notice> = (2..=10).map(|id| notice(id, "/ok")).collect();
        many.push(notice(1, "/a"));
        many.push(notice(1, "/b"));
        assert!(Badge::of(11, many).is_err());
    }
}
