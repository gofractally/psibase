//! TEAMS' BADGE, in the one form every app says its badge in
//! (`psibase_client_plugin::badge`): how many conversations addressed to the
//! person hold something they have not viewed, and what Teams would tell
//! them now.
//!
//! - `count`: THE CONVERSATIONS ADDRESSED TO THE PERSON that hold a message
//!   they have not viewed, each ONE however many it holds: a direct
//!   conversation; and a channel where such a message MENTIONS them. A
//!   channel with talk that does not mention them is not one of the count:
//!   that is shown inside Teams (`unread`).
//! - A NOTICE for each such conversation, about ONE message of it: the
//!   newest they have not viewed (in a channel: the newest that mentions
//!   them). `title`: who wrote it, and for a channel "in" the team. `text`:
//!   its first line that has anything in it; "Picture" where it has no
//!   words. `path`: the conversation's own place in the page ([`path_of`]).
//! - `id` and `at` are FROM THE MESSAGE ITSELF, as its author's file
//!   carries it: the time it says and its id ([`notice_id`]). Never this
//!   device's clock.
//! - WHAT A MESSAGE IS: one the conversation itself shows
//!   (`fold::is_message`). An answer that is only in its thread is not
//!   counted, whoever it mentions: no view marks a thread as viewed yet.
//! - WHEN IT IS VIEWED: a view says so (`mark_read`). How far each
//!   conversation was read is kept on this device (`Read`), so on a device
//!   where Teams was never opened everything written to the person waits.
//!
//! WHAT THE PLUGIN KNOWS IS WHAT IT LAST READ. Teams has no service:
//! everything is files of the members, and nothing tells the plugin that a
//! teammate's file changed. Every team is read ONCE when an account is
//! signed in ([`started`]); after that the value is as of the last time a
//! view asked for the files again (`refresh`) or a teammate's open page said
//! "I wrote something" (`heard`). No timer here, and nothing is read again
//! on a clock.
//!
//! THE CHAIN'S TIME IS NOT KNOWN HERE (the host hands a plugin block
//! numbers, and Teams has no service whose answers could carry a time). So
//! a message whose author stamped it with a time that has not come is a
//! notice like any other, with the id and the `at` it says: the reader
//! holds it back.
//!
//! THE KEEPER (`badge::say`) is handed the value wherever it can have
//! changed ([`look`]): a team's files were read, a direct conversation was,
//! the person viewed something, a teammate's name was read, an account was
//! signed in.

use super::{
    held_names, held_of, is_account, is_channel_name, is_id, own, read_directs, read_team,
    unread_of, with_held, Stored, STATE,
};
use crate::fold;
use psibase_client_plugin::badge::{self as form, Badge, Notice};
use psibase_client_plugin::{self as pcp, Result};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use teams_client_api::Line;

/// What a notice says of a message that is pictures and no words.
pub const PICTURE: &str = "Picture";

/// A NOTICE'S ID, FROM THE MESSAGE ITSELF: the time it says in milliseconds
/// (44 bits: to the year 2527, and a later time is that), then the first 20
/// bits of its id (an id is 32 hex digits; one that is not counts as 0), so
/// that two messages of one millisecond are two notices. A message that
/// says a later time has a greater id.
pub fn notice_id(at_ms: u64, id: &str) -> u64 {
    const TIME_MAX: u64 = (1 << 44) - 1;
    let low = match is_id(id) {
        true => u64::from_str_radix(&id[..5], 16).unwrap_or(0),
        false => 0,
    };
    (at_ms.min(TIME_MAX) << 20) | low
}

/// A CONVERSATION'S OWN PLACE IN THE PAGE: what the page opens at
/// (`site/js/ways.js`, `place`).
pub fn path_of(team: &str, conversation: &str) -> String {
    format!("/?team={team}&open={conversation}")
}

/// What a message says, in a line: the first line of its words that has
/// anything in it; with no words, what it is.
fn words_of(line: &Line) -> String {
    match line.text.lines().map(str::trim).find(|l| !l.is_empty()) {
        Some(first) => first.to_string(),
        None if line.pictures.is_empty() => String::new(),
        None => PICTURE.to_string(),
    }
}

/// The conversations of a team that can be addressed to the person (`me`:
/// their account number), from what is held: its channels, and every
/// teammate whose direct conversation with them is held. Only under a name
/// this app gives one (a channel's id as `create_channel` takes it, a
/// teammate's account): the name is in the notice's path, and a member's
/// file can call a channel anything.
fn conversations(me: u64, team: &str) -> Vec<String> {
    with_held(team, |held| {
        let files: Vec<(&str, &Stored)> = held.files.iter().map(|(a, f)| (a.as_str(), f)).collect();
        let channels = fold::channels(&files)
            .into_iter()
            .map(|channel| channel.id)
            .filter(|id| is_channel_name(id));
        let direct = held
            .direct
            .keys()
            .filter(|(from, to)| {
                is_account(from) && fold::number(to) == Some(me) && fold::number(from) != Some(me)
            })
            .map(|(from, _)| format!("@{from}"));
        channels.chain(direct).collect()
    })
}

/// THE BADGE AS IT IS NOW, from what is held, and the account it is of.
pub async fn now() -> Result<(String, Badge)> {
    let (of, teams) = STATE.with(|s| {
        let state = s.borrow();
        let teams = state.own.as_ref().map(|own| own.teams.clone());
        (state.of.clone(), teams.unwrap_or_default())
    });
    // (Nobody is signed in, or the person's own record could not be opened here: nothing is known.)
    let Some(me) = fold::number(&of) else {
        return Ok((of, Badge::default()));
    };
    let mut waiting = 0;
    let mut notices: Vec<Notice> = Vec::new();
    for team in teams.iter().filter(|team| is_id(&team.id)) {
        for conversation in conversations(me, &team.id) {
            let direct = conversation.starts_with('@');
            let unread = unread_of(&of, &team.id, &conversation).await?;
            // (Oldest first: the newest that is addressed to the person is the last.)
            let Some(line) = unread
                .iter()
                .rev()
                .find(|line| direct || fold::mentions(line, me))
            else {
                continue;
            };
            waiting += 1;
            let who = held_names(std::slice::from_ref(&line.author))
                .remove(&line.author)
                .unwrap_or_default();
            notices.push(Notice {
                id: notice_id(line.at_ms, &line.id),
                title: match direct {
                    true => who,
                    false => format!("{who} in {}", team.name),
                },
                text: words_of(line),
                path: path_of(&team.id, &conversation),
                at: u32::try_from(line.at_ms / 1000).unwrap_or(u32::MAX),
            });
        }
    }
    // TWO NOTICES NEVER HAVE ONE ID: the form refuses such a value whole, and whoever writes in two of the
    // person's conversations chooses both messages' times and ids. Of two that would, the same one stays on
    // every device.
    notices.sort_by(|a, b| b.id.cmp(&a.id).then_with(|| a.path.cmp(&b.path)));
    notices.dedup_by_key(|notice| notice.id);
    Ok((of, Badge::of(waiting, notices)?))
}

// ---- the first read ----

/// Where the first read of every team stands, for the account that is signed in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum First {
    /// Not begun, or it failed (the person's own record could not be opened here).
    #[default]
    No,
    Running,
    Done,
}

thread_local! {
    /// A look at the badge was asked for and has not begun.
    static DUE: Cell<bool> = const { Cell::new(false) };
    /// Who waits for a first read that is running.
    static WAITING: RefCell<Vec<Waker>> = const { RefCell::new(Vec::new()) };
}

fn first() -> First {
    STATE.with(|s| s.borrow().first)
}

/// Says where the first read of the account `of` stands. Whether that is
/// still the account signed in (else nothing is said: the read was another's).
fn set_first(of: &str, first: First) -> bool {
    STATE.with(|s| {
        let mut state = s.borrow_mut();
        let mine = state.of == of;
        if mine {
            state.first = first;
        }
        mine
    })
}

/// No first read is running any more (it ended, or another account was
/// signed in): whoever waited looks again.
fn wake() {
    for waker in WAITING.take() {
        waker.wake();
    }
}

/// Another account was signed in: whoever waited for the first read of the
/// one before looks again, and a look that was asked for it is not this
/// account's.
pub(crate) fn rested() {
    DUE.set(false);
    wake();
}

/// Ready when no first read is running.
struct Rested;

impl Future for Rested {
    type Output = ();
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        if first() != First::Running {
            return Poll::Ready(());
        }
        WAITING.with(|waiting| waiting.borrow_mut().push(context.waker().clone()));
        Poll::Pending
    }
}

/// Everything the badge of the account `of` is made from, read once: every
/// team the person is in, and in each what every teammate wrote to them.
/// Once another account is signed in nothing more is read for this one.
async fn first_read(of: &str) -> Result<()> {
    for team in own().await?.teams {
        if held_of() != of {
            break;
        }
        read_team(&team).await?;
        if held_of() != of {
            break;
        }
        read_directs(&team).await;
    }
    Ok(())
}

/// EVERY TEAM OF THE ACCOUNT THAT IS SIGNED IN WAS READ ONCE: read now if
/// it was not, by one task however many ask (the others wait for it).
/// False: it could not be (the person's own record does not open on this
/// device now); whoever asks next tries again.
pub async fn started() -> bool {
    loop {
        match first() {
            First::Done => return true,
            First::Running => Rested.await,
            First::No => {
                let of = held_of();
                set_first(&of, First::Running);
                let read = first_read(&of).await.is_ok();
                let mine = set_first(&of, if read { First::Done } else { First::No });
                wake();
                if mine {
                    return read;
                }
                // (Another account was signed in while it was read: the same again, for that one.)
            }
        }
    }
}

/// THE BADGE MAY BE ANOTHER NOW: it is looked at once whoever changes what
/// is held is done (however many asked meanwhile, and not before every team
/// was read once), and the keeper is handed the value, which it says to the
/// views only where it is another than the account was last told.
pub fn look() {
    if DUE.replace(true) {
        return;
    }
    pcp::spawn(async {
        let whole = started().await;
        // (What changes from here on is looked at again.)
        DUE.set(false);
        if whole {
            let (of, value) = now().await?;
            form::say(&of, &value);
        }
        Ok(())
    });
}
