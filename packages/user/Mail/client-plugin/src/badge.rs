//! MAIL'S BADGE, in the one form every app says its badge in
//! (`psibase_client_plugin::badge`): how many letters wait for the person,
//! and what Mail would tell them now.
//!
//! - `count`: THE LETTERS OF THE INBOX THAT THE PERSON HAS NOT OPENED on
//!   this device, of those the vault could open. A letter that could not be
//!   opened (`Inbox::unopened`) is not one: there is nothing to view. The
//!   count goes down when the person opens a letter (`mark_read`), and
//!   never because a list was shown.
//! - A NOTICE for each of the newest of them. `title`: who wrote it, as
//!   the inbox names the sender. `text`: the subject. `path`: the letter's
//!   own place in the app, `/l/<id>` ([`path_of`]).
//! - `id` and `at` are FROM THE LETTER, AND NEVER LATER THAN WHEN THIS
//!   DEVICE FIRST SAW IT: the time the letter is ordered by
//!   (`Message::order_ms`) and its id ([`notice_id`]). A letter is a
//!   sealed file, not a row of the chain, so its time is ITS SENDER'S
//!   WORD, any number at all; the plugin cannot know the chain's time (its
//!   host hands it block numbers, and Mail's service answers no time). So
//!   a letter dated in the future counts as a letter first seen now: it is
//!   a notice like any new letter and takes a place only as one, and eight
//!   of them do not keep the places of the eight newest for ever. For a
//!   letter whose own time is believed (it is not later than when it was
//!   first seen) the id is the same on every device; for one that is not,
//!   two devices may make two ids, as each first saw it at its own moment.
//! - WHAT THE PLUGIN KNOWS is the inbox AS IT WAS LAST READ, kept in
//!   memory for the account signed in ([`keep`]): read by `inbox` (a view
//!   asked), and once by `badge` where nothing was read for the account
//!   yet. NOTHING TELLS THE PLUGIN OF A NEW LETTER (the service has no
//!   events, and a later letter of a pair changes only its sender's file),
//!   and nothing here reads a clock or starts a timer: with Mail closed
//!   the count stands as of the last read. Nothing read, or not readable:
//!   0 and no notices.
//!
//! THE KEEPER (`badge::say`) is handed the value after each read of the
//! inbox ([`read`]) and when a letter is opened ([`opened`]).

use crate::api::{Inbox, Message};
use crate::letters;
use psibase_client_plugin::badge::{self, Badge, Notice};
use psibase_client_plugin::Result;
use std::cell::RefCell;

thread_local! {
    /// The inbox as it was last read, and the account it is of.
    static HELD: RefCell<Option<(String, Inbox)>> = const { RefCell::new(None) };
}

/// A NOTICE'S ID, FROM THE LETTER ITSELF: the time the letter is ordered
/// by in milliseconds (44 bits: to the year 2527, and a later time is that), then
/// the first 20 bits of the letter's id, so that two letters of one
/// millisecond are two notices. A letter that says a later time has a
/// greater id. The same on every device: nothing of it is the device's.
pub fn notice_id(time_ms: u64, id: &[u8]) -> u64 {
    const TIME_MAX: u64 = (1 << 44) - 1;
    let byte = |at: usize| u64::from(id.get(at).copied().unwrap_or(0));
    (time_ms.min(TIME_MAX) << 20) | (byte(0) << 12) | (byte(1) << 4) | (byte(2) >> 4)
}

/// A letter's own place in the app: what a press on its notice opens.
pub fn path_of(id: &str) -> String {
    format!("/l/{id}")
}

fn notice_of(letter: &Message) -> Notice {
    Notice {
        id: notice_id(
            letter.order_ms,
            &letters::unhex(&letter.id).unwrap_or_default(),
        ),
        title: letter.from.clone(),
        text: letter.subject.clone(),
        path: path_of(&letter.id),
        at: u32::try_from(letter.order_ms / 1000).unwrap_or(u32::MAX),
    }
}

/// THE BADGE OF AN INBOX: its unread letters counted, and a notice for
/// each of the newest of them.
pub fn of(inbox: &Inbox) -> Result<Badge> {
    let waiting = inbox.letters.iter().filter(|letter| letter.unread);
    let count = waiting.clone().count() as u32;
    let mut notices: Vec<Notice> = waiting.map(notice_of).collect();
    // TWO NOTICES NEVER HAVE ONE ID: the form refuses such a value whole, and whoever writes two letters
    // chooses both times and both ids. Of two that would, the same one stays on every device.
    notices.sort_by(|a, b| b.id.cmp(&a.id).then_with(|| a.path.cmp(&b.path)));
    notices.dedup_by_key(|notice| notice.id);
    Badge::of(count, notices)
}

/// Whether an inbox of `user` is held.
pub fn holds(user: &str) -> bool {
    HELD.with(|held| held.borrow().as_ref().is_some_and(|(of, _)| of == user))
}

/// The inbox of `user` as it was read now: what the badge is said from
/// until the next read.
pub fn keep(user: &str, inbox: &Inbox) {
    HELD.with(|held| *held.borrow_mut() = Some((user.to_string(), inbox.clone())));
}

/// THE BADGE OF `user` AS IT IS NOW: of the inbox held for that account;
/// with none held, what the plugin knows: nothing.
pub fn now(user: &str) -> Result<Badge> {
    HELD.with(|held| match held.borrow().as_ref() {
        Some((of_user, inbox)) if of_user == user => of(inbox),
        _ => Ok(Badge::default()),
    })
}

/// The inbox of `user` was read: it is kept, and the keeper is handed the
/// badge, which it says to the views only where it is another than the
/// account was last told.
pub fn read(user: &str, inbox: &Inbox) -> Result<()> {
    keep(user, inbox);
    badge::say(user, &now(user)?);
    Ok(())
}

/// `user` opened the letter `id` (32 hex digits) on this device: in the
/// inbox held it waits no longer, and the keeper is handed the badge. With
/// no inbox held for the account there is nothing to say.
pub fn opened(user: &str, id: &str) -> Result<()> {
    let known = HELD.with(|held| match held.borrow_mut().as_mut() {
        Some((of_user, inbox)) if of_user == user => {
            for letter in inbox.letters.iter_mut().filter(|letter| letter.id == id) {
                letter.unread = false;
            }
            true
        }
        _ => false,
    });
    if known {
        badge::say(user, &now(user)?);
    }
    Ok(())
}

/// `user` is the account signed in now (empty: nobody): an inbox held of
/// another account is dropped. Nobody is told anything by this: the badge
/// of the new account is said when its inbox was read.
pub fn signed_in(user: &str) {
    if !holds(user) {
        HELD.with(|held| *held.borrow_mut() = None);
    }
}

/// Nothing is held: a module as new (the tests' played host starts one).
#[cfg(not(target_arch = "wasm32"))]
pub fn forget() {
    HELD.with(|held| *held.borrow_mut() = None);
}
