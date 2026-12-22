//! THE NEXT BATCH'S START. A withdrawal waits (status 0) until somebody
//! has the bridge make the batch that pays it (`makeBatch`), which the
//! bridge takes from the time it named for the withdrawal (`due`). Nobody
//! else is needed for that: the person whose withdrawal it is can start it.
//!
//! WHO STARTS IT. The person, by a press (`make_batch`), once the time has
//! come; or this plugin, where the person switched "Background
//! transactions" on for this app in their client (`host::background`): a
//! transaction the plugin sends of its own accord, signed with no question,
//! which the client tells the person of. Nothing else sends it: no page
//! does without a press.
//!
//! WHEN. Nothing here reads a clock and nothing is read because time
//! passed. The plugin asks its client for ONE wake (`host::wake_at`), at
//! the earliest time the bridge named for a waiting withdrawal of the
//! account's, a little late ([`MARGIN`]). When it comes, with the switch
//! on, the batch is started: ONCE for that time. Then the open queries
//! are answered again: `mine`'s `startable` is true from there (the press
//! is offered only once the plugin's own start is over, so that the two
//! are never sent side by side), and what was refused is said (`mine`'s
//! `startSaid`) until a start is applied or the person presses.
//!
//! WHO IS FIRST. Each withdrawal has its own time, and the batch the
//! oldest one starts takes the others with it: the bridge then says each
//! is in a batch, and a plugin that hears it starts nothing. Where the
//! bridge or its relay is stopped when the time comes nothing is started,
//! and nothing is started by itself when it runs again (every open app
//! would send at the same moment): the press is offered.

use crate::live;
use btcbridge::Wrapper as Service;
use psibase::ServiceWrapper;
use psibase_client_plugin::{self as pcp, host, Error, Result};
use std::cell::{Cell, RefCell};

/// How long after the time the bridge named the plugin is woken, in
/// seconds: this device's clock may be ahead of the chain's, which is what
/// the bridge goes by.
pub const MARGIN: u64 = 3;

/// The purpose the person reads beside their client's question
/// (`host::background_ask`).
pub const REASON: &str = "Start the Bitcoin payment of your withdrawals when it is due";

/// What the person is told a transaction sent here in the background was
/// (`submit_under`).
pub const WORDS: &str = "Start the Bitcoin payment that pays your withdrawal";

/// The bridge's refusal where no withdrawal waits any more: somebody else
/// started the batch. Nothing to say to the person.
const NOTHING_WAITS: &str = "No pending withdrawals";

/// What a call ends with where somebody else signed in while it waited.
const GONE: &str = "another account signed in meanwhile";

/// What is kept for the account signed in: none of it outlives the plugin.
#[derive(Default)]
struct Kept {
    user: String,
    /// The time the one wake was last asked for, and which asking that
    /// was; 0: none is asked.
    armed: u64,
    asking: u64,
    /// The client cannot wake a plugin (it has no such call).
    blind: bool,
    /// The time (`due`) whose wake came, and was dealt with.
    came: u64,
    /// A wake is being dealt with: the plugin's own start may be on its way.
    busy: bool,
    /// The person's switch, as the client last said.
    on: bool,
    /// The time (`due`) the plugin started a batch for, of its own accord.
    sent: u64,
    /// Why that was not applied; empty: nothing was refused.
    said: String,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
    /// How many wakes were asked for: each asking has its number.
    static ASKINGS: Cell<u64> = const { Cell::new(0) };
}

/// What is kept for `user`: another account's is nobody's now.
fn kept<R>(user: &str, f: impl FnOnce(&mut Kept) -> R) -> R {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.user != user {
            *kept = Kept {
                user: user.to_string(),
                ..Kept::default()
            };
        }
        f(&mut kept)
    })
}

/// ANOTHER ACCOUNT SIGNED IN WHILE SOMETHING OF `user`'S WAITED: what is
/// kept for `user` is dropped, if nobody else's took its place yet. (It
/// would otherwise say that a wake is asked for, or that a start is on
/// its way, when `user` is back: neither is, and the press would never
/// be offered.)
fn gone(user: &str) {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.user == user {
            *kept = Kept::default();
        }
    })
}

/// A new client: nothing is kept. For this crate's tests.
#[doc(hidden)]
pub fn reset() {
    KEPT.with(|kept| *kept.borrow_mut() = Kept::default());
}

/// What `mine` says of the start, for `user`, whose earliest waiting
/// withdrawal's time is `due` (0: none waits) at a bridge that is `open`
/// (set up, and neither it nor its relay stopped): whether a press may
/// start the batch now, the person's switch, and what the plugin's own
/// start was refused with. Where one waits the client is asked to wake
/// the plugin at its time ([`watch`]).
pub fn shown(user: &str, due: u64, open: bool) -> (bool, bool, String) {
    if due != 0 {
        watch(user, due);
    }
    kept(user, |k| {
        (
            open && due != 0 && !k.busy && (k.blind || k.came == due),
            k.on,
            k.said.clone(),
        )
    })
}

/// `user`'s earliest waiting withdrawal's time is `due`, as a query that
/// selects `mine` is answered: has the client wake the plugin then (once
/// for each such time), and asks it for the person's switch. A time that
/// has passed is woken for at once.
fn watch(user: &str, due: u64) {
    let at = due + MARGIN;
    let asking = kept(user, |k| {
        if k.blind || k.armed == at {
            return None;
        }
        k.armed = at;
        k.asking = ASKINGS.with(|n| n.replace(n.get() + 1) + 1);
        Some(k.asking)
    });
    let Some(asking) = asking else {
        return;
    };
    let who = user.to_string();
    pcp::spawn(async move {
        // (For what the line says: nobody is asked.)
        switch(&who).await;
        Ok(())
    });
    let who = user.to_string();
    pcp::spawn(async move {
        let came = host::wake_at(at).await;
        if host::user() != who {
            gone(&who);
            return Ok(());
        }
        match came {
            Ok(()) => woke(&who, due).await,
            // This client cannot wake a plugin: the press is offered
            // while a withdrawal waits (the bridge refuses one too early).
            Err(error) if error.is_unknown_method() => {
                kept(&who, |k| k.blind = true);
                live::tell();
            }
            // Another wake took this one's place: nothing. Otherwise the
            // app's last page closed: the next query asks again.
            Err(_) => kept(&who, |k| {
                if k.asking == asking {
                    k.armed = 0;
                }
            }),
        }
        Ok(())
    });
}

/// Asks the client for `user`'s switch, and keeps its word. `None`:
/// another account signed in meanwhile.
async fn switch(user: &str) -> Option<bool> {
    let on = host::background().await.unwrap_or(false);
    if host::user() != user {
        return None;
    }
    switched(user, on);
    Some(on)
}

fn switched(user: &str, on: bool) {
    if kept(user, |k| std::mem::replace(&mut k.on, on)) != on {
        live::tell();
    }
}

/// The time came. Where a withdrawal of `user`'s still waits from `due`
/// at an open bridge and the person's switch is on, the batch is started,
/// once for that time; then the press is offered.
async fn woke(user: &str, due: u64) {
    if live::waits(user, due) {
        kept(user, |k| k.busy = true);
        live::tell();
        if start(user, due).await.is_none() {
            gone(user);
            return;
        }
    }
    kept(user, |k| {
        k.busy = false;
        k.came = due;
    });
    live::tell();
}

/// The plugin's own start, where the person's switch is on. `None`:
/// another account signed in meanwhile.
async fn start(user: &str, due: u64) -> Option<()> {
    let on = switch(user).await?;
    let send =
        on && live::waits(user, due) && kept(user, |k| std::mem::replace(&mut k.sent, due) != due);
    if !send {
        return Some(());
    }
    let action = Service::pack().makeBatch();
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let sent = transaction.submit_under(WORDS).await;
    if host::user() != user {
        return None;
    }
    let said = match sent {
        Err(error) if !error.to_string().contains(NOTHING_WAITS) => error.to_string(),
        _ => String::new(),
    };
    if said.is_empty() {
        // (Where the service's events are not followed, what is the
        // account's own is read again.)
        live::own_command();
    }
    kept(user, |k| k.said = said);
    Some(())
}

/// The person presses to start the batch themselves: what the plugin's
/// own start was refused with is said no longer.
pub fn pressed(user: &str) {
    if kept(user, |k| !std::mem::take(&mut k.said).is_empty()) {
        live::tell();
    }
}

/// Has the client ask the person, once, whether this app may send in the
/// background (inside a call of the app's own page). Whether it is on. A
/// time that has come is then woken for again, and started.
pub async fn ask(user: &str) -> Result<bool> {
    let on = host::background_ask(REASON).await?;
    if host::user() != user {
        return Err(Error::new(GONE));
    }
    switched(user, on);
    if on {
        kept(user, |k| k.armed = 0);
        live::tell();
    }
    Ok(on)
}
