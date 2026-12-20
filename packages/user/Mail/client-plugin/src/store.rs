//! WHAT THE PLUGIN HOLDS, for the account signed in and for no other: the
//! inbox and the letters sent AS THEY WERE LAST READ, and the letters being
//! sent. In memory. (What outlives the plugin is the device's sealed rows,
//! [`crate::kept`]: a read is answered from them where nothing changed.)
//! Every open live query ([`crate::query::Root`]) and
//! the badge ([`crate::badge`]) are answered from here.
//!
//! - READ when a query that selects a folder is opened and the folder is
//!   not held, and when a view says so (`check`). NOTHING TELLS THE PLUGIN
//!   OF A NEW LETTER, and nothing here reads because time passed.
//! - A READ UNDER WAY IS THE READ: whoever asks for the same folder
//!   meanwhile waits for it, and no second one is started.
//! - WHAT THE PERSON DOES HERE changes what is held at once, with no read:
//!   a letter opened ([`opened`]), a letter sent ([`sent_one`]).
//! - THE ACCOUNT IS COMPARED BY NUMBER ([`same`]), never by its text.
//! - Another account signs in: everything held is dropped ([`signed_in`]).
//!
//! After every change [`changed`] is announced: each open query is
//! evaluated again, and says something only where its answer is another.

use crate::api::{Inbox, Message};
use crate::query::{Read, Root};
use crate::{badge, letters};
use psibase_client_plugin::badge as pcp_badge;
use psibase_client_plugin::{kind, now_ms, Error, Result, Signal};
use std::cell::RefCell;
use std::rc::Rc;

type Folder<T> = std::result::Result<Option<Read<T>>, String>;

struct Held {
    user: String,
    inbox: Folder<Inbox>,
    sent: Folder<Vec<Message>>,
    pending: Rc<Vec<Message>>,
    reading_inbox: bool,
    reading_sent: bool,
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// What is held changed: each open query is evaluated again.
    static CHANGED: Signal = Signal::new();
}

/// ONE ACCOUNT: the two texts name the same number. (A text that names no
/// account is the same only as itself.)
pub fn same(one: &str, other: &str) -> bool {
    match (letters::account(one), letters::account(other)) {
        (Some(one), Some(other)) => one == other,
        (None, None) => one == other,
        _ => false,
    }
}

/// What is held changed.
pub fn changed() -> Signal {
    CHANGED.with(Signal::clone)
}

fn announce() {
    // (Where the module itself is going away there is nobody to tell.)
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// What is held of `user`, if anything is.
fn held<R>(user: &str, read: impl FnOnce(&mut Held) -> R) -> Option<R> {
    HELD.with(|held| {
        held.borrow_mut()
            .as_mut()
            .filter(|held| same(&held.user, user))
            .map(read)
    })
}

/// What is held of `user`, begun empty where nothing is (what was held of another account is dropped).
fn of<R>(user: &str, change: impl FnOnce(&mut Held) -> R) -> R {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if !held.as_ref().is_some_and(|held| same(&held.user, user)) {
            *held = Some(Held {
                user: user.to_string(),
                inbox: Ok(None),
                sent: Ok(None),
                pending: Rc::new(Vec::new()),
                reading_inbox: false,
                reading_sent: false,
            });
        }
        change(held.as_mut().expect("held"))
    })
}

/// What a query of `user` is answered from now.
pub fn root(user: &str) -> Root {
    held(user, |held| {
        Root::of(
            user,
            held.inbox.clone(),
            held.sent.clone(),
            held.pending.clone(),
        )
    })
    .unwrap_or_else(|| Root::of(user, Ok(None), Ok(None), Rc::new(Vec::new())))
}

/// The inbox of `user` as it is held; none: not read, or not readable.
pub fn inbox(user: &str) -> Option<Rc<Inbox>> {
    held(user, |held| held.inbox.clone().ok().flatten())
        .flatten()
        .map(|read| read.what)
}

/// The letters `user` sent as they are held; none: not read, or not readable.
pub fn sent(user: &str) -> Option<Rc<Vec<Message>>> {
    held(user, |held| held.sent.clone().ok().flatten())
        .flatten()
        .map(|read| read.what)
}

/// Why a folder could not be read, as a query's answer says it.
fn reason(error: &Error) -> String {
    match error.kind() {
        kind::VAULT_LOCKED => crate::api::live::VAULT_LOCKED.to_string(),
        kind::NOT_SIGNED_IN => crate::api::live::NOT_SIGNED_IN.to_string(),
        _ if error.text().is_empty() => "it could not be read".to_string(),
        _ => error.text().to_string(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Inbox,
    Sent,
}

fn reading(held: &mut Held, which: Which) -> &mut bool {
    match which {
        Which::Inbox => &mut held.reading_inbox,
        Which::Sent => &mut held.reading_sent,
    }
}

/// A read under way. It ends when this is let go of, also where the task
/// that reads is dropped in the middle (a query that was withdrawn):
/// whoever waits for the read is woken and reads for itself.
struct Reading(String, Which);

impl Drop for Reading {
    fn drop(&mut self) {
        // (Where the module itself is going away, what it held is gone already.)
        let _ = HELD.try_with(|held| {
            if let Ok(mut held) = held.try_borrow_mut() {
                if let Some(held) = held.as_mut().filter(|held| same(&held.user, &self.0)) {
                    *reading(held, self.1) = false;
                }
            }
        });
        announce();
    }
}

/// Waits for a read of `which` that is under way. Whether there was one.
async fn waited(user: &str, which: Which) -> bool {
    let mut any = false;
    while held(user, |held| *reading(held, which)).unwrap_or(false) {
        any = true;
        changed().wait().await;
    }
    any
}

/// Whether `which` is held (`Ok(true)`), was not read, or why it could not be read.
fn state(held: &Held, which: Which) -> std::result::Result<bool, String> {
    match which {
        Which::Inbox => held.inbox.as_ref().map(Option::is_some),
        Which::Sent => held.sent.as_ref().map(Option::is_some),
    }
    .map_err(String::clone)
}

/// What a read brought.
enum Brought {
    Inbox(Inbox),
    Sent(Vec<Message>),
}

/// THE FOLDER `which` OF `user` IS HELD after this, or it says why not.
/// `again`: it is read though one is held (a view said so); else only
/// where none is. Where a read fails and the folder is held, that one
/// stays. ONE FUNCTION FOR BOTH FOLDERS: what holds for one holds for
/// the other.
async fn load(user: &str, which: Which, again: bool) -> Result<()> {
    if waited(user, which).await {
        return match held(user, |held| state(held, which)) {
            Some(Ok(true)) => Ok(()),
            Some(Err(why)) => Err(Error::new(why)),
            _ => Err(Error::new("it could not be read")),
        };
    }
    if !again && held(user, |held| state(held, which)) == Some(Ok(true)) {
        return Ok(());
    }
    of(user, |held| *reading(held, which) = true);
    let reading = Reading(user.to_string(), which);
    let read = match which {
        Which::Inbox => crate::read_inbox(user).await.map(Brought::Inbox),
        Which::Sent => crate::read_sent(user).await.map(Brought::Sent),
    };
    // (Another account signed in meanwhile: nothing is held of this one, and what was read is nobody's.)
    let outcome = held(user, |held| match read {
        Ok(Brought::Inbox(inbox)) => {
            held.inbox = Ok(Some(Read {
                what: Rc::new(inbox),
                read_ms: now_ms(),
            }));
            Ok(())
        }
        Ok(Brought::Sent(letters)) => {
            held.sent = Ok(Some(Read {
                what: Rc::new(letters),
                read_ms: now_ms(),
            }));
            Ok(())
        }
        Err(error) => {
            if state(held, which) != Ok(true) {
                match which {
                    Which::Inbox => held.inbox = Err(reason(&error)),
                    Which::Sent => held.sent = Err(reason(&error)),
                }
            }
            Err(error)
        }
    });
    drop(reading);
    outcome.unwrap_or_else(|| Err(Error::new("another account signed in")))
}

/// THE INBOX OF `user` IS HELD after this, or it says why not ([`load`]).
/// `say`: the keeper is handed the badge of what was read (a view's read;
/// the badge's own read answers its asker and is no event).
pub async fn load_inbox(user: &str, again: bool, say: bool) -> Result<()> {
    load(user, Which::Inbox, again).await?;
    if say {
        // (The event goes out only where the value is another than the account was last told.)
        pcp_badge::say(user, &badge::now(user)?);
    }
    Ok(())
}

/// THE LETTERS `user` SENT ARE HELD after this, or it says why not ([`load`]).
pub async fn load_sent(user: &str, again: bool) -> Result<()> {
    load(user, Which::Sent, again).await
}

/// A folder that could not be read is one that was not read: the next
/// query that selects it reads. (Said when a query is opened.)
pub fn forget_failures(user: &str) {
    held(user, |held| {
        if held.inbox.is_err() {
            held.inbox = Ok(None);
        }
        if held.sent.is_err() {
            held.sent = Ok(None);
        }
    });
}

/// An inbox of `user`, as read now, is what is held (no read: the tests' and the badge's own door).
pub fn keep_inbox(user: &str, inbox: &Inbox) {
    of(user, |held| {
        held.inbox = Ok(Some(Read {
            what: Rc::new(inbox.clone()),
            read_ms: now_ms(),
        }))
    });
    announce();
}

/// `user` opened the letter `id` (32 hex digits) on this device: in the
/// inbox held it waits no longer, the open queries say so and the keeper
/// is handed the badge. With no inbox held there is nothing to say.
pub fn opened(user: &str, id: &str) -> Result<()> {
    let known = held(user, |held| match &mut held.inbox {
        Ok(Some(read)) => {
            let inbox = Rc::make_mut(&mut read.what);
            for letter in inbox.letters.iter_mut().filter(|letter| letter.id == id) {
                letter.unread = false;
            }
            true
        }
        _ => false,
    })
    .unwrap_or(false);
    if known {
        announce();
        pcp_badge::say(user, &badge::now(user)?);
    }
    Ok(())
}

/// `user` sent `letter` here and it is stored: where the letters sent are
/// held it is one of them now, with no read.
pub fn sent_one(user: &str, letter: Message) {
    let known = held(user, |held| match &mut held.sent {
        Ok(Some(read)) => {
            let mut all = (*read.what).clone();
            all.push(letter);
            read.what = Rc::new(letters::newest_first(all));
            true
        }
        _ => false,
    })
    .unwrap_or(false);
    if known {
        announce();
    }
}

/// A LETTER BEING SENT by `user`: among the letters sent it is shown as
/// pending until this is let go of (stored, refused, or the task that
/// sends it dropped in the middle).
#[must_use = "the letter is pending for as long as this is kept"]
pub struct Pending(String, String);

/// `letter` is being sent by `user`, from now until what this returns is let go of.
pub fn pending(user: &str, letter: Message) -> Pending {
    let id = letter.id.clone();
    of(user, |held| {
        let mut all = (*held.pending).clone();
        all.insert(0, letter);
        held.pending = Rc::new(all);
    });
    announce();
    Pending(user.to_string(), id)
}

impl Drop for Pending {
    fn drop(&mut self) {
        // (Where the module itself is going away, what it held is gone already.)
        let _ = HELD.try_with(|held| {
            if let Ok(mut held) = held.try_borrow_mut() {
                if let Some(held) = held.as_mut().filter(|held| same(&held.user, &self.0)) {
                    let mut all = (*held.pending).clone();
                    all.retain(|letter| letter.id != self.1);
                    held.pending = Rc::new(all);
                }
            }
        });
        announce();
    }
}

/// `user` is the account signed in now (empty: nobody): what is held of
/// another account is dropped, and the open queries are evaluated again.
/// Nobody is told a badge by this: the new account's is said when its
/// inbox was read.
pub fn signed_in(user: &str) {
    crate::kept::signed_in(user);
    let other = HELD.with(|held| {
        let mut held = held.borrow_mut();
        let other = held.as_ref().is_some_and(|held| !same(&held.user, user));
        if other {
            *held = None;
        }
        other
    });
    if other {
        announce();
    }
}

/// Nothing is held: a module as new (the tests' played host starts one).
#[cfg(not(target_arch = "wasm32"))]
pub fn forget() {
    crate::kept::forget();
    HELD.with(|held| *held.borrow_mut() = None);
}
