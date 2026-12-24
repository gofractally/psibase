//! An app's folder in a user's files (the design book's Files page,
//! "An app's folder in a user's files": IP-R15 to IP-R19).
//!
//! - THE FOLDER is `apps/<app>/` of the user's own files: an ordinary
//!   folder, with a content id, served like any other. `apps` in an
//!   account's top folder is kept for this.
//! - THE GRANT is one row, keyed by user and app, that ONLY THE USER
//!   writes (`grant`, `grantFirst`, `revoke`): a quota in bytes. An app
//!   stores nothing for a user who has not granted it. `revoke` leaves a
//!   row that says the user ENDED it (`AppEnded`), for every app: only
//!   the user's own `grant` gives it again. A quota of 0 is a grant too:
//!   the app may take files out of its folder and can add nothing (a
//!   write is refused only where it leaves the folder larger than it was
//!   and over the quota); `revoke` ends removals as well.
//! - A WRITE BY THE APP is the user's own transaction, built by the Files
//!   client plugin for the app that called it, ending in `setAppPath`,
//!   which checks the grant and the quota HERE, so the bound holds for
//!   every client. What is counted is the size the folder's entry carries
//!   in `apps` (the bytes of everything under it): one read. A write that
//!   leaves the folder over the quota is refused, unless it leaves the
//!   folder no larger than it was. `revoke` ends the app's writes; the
//!   files stay until the user deletes them.
//! - THE USER'S OWN EDITS (`setPath`, `unpin`, ... on `/apps/...`) are not
//!   bound by the quota: the quota limits the app.
//!
//! AN APP AN ACCOUNT ADDED IN THE APP STORE (gofractally/psibase#2624)
//! is given [`ADDED_QUOTA`] the first time it uses the account's files,
//! by `grantFirst` leading that write (the Files client plugin sends it
//! only for an app the store says the account added); one whose listing
//! states a need is given that by the account's own `grant` in the
//! transaction that adds it; and it loses either by `revoke` in the one
//! that removes it. Nothing here knows the store.
//!
//! NOT IN THE BOOK, AND FLAGGED FOR ITS OWNER (2026-12-11): A DEFAULT
//! GRANT. The network (this service's own account, and nobody else) may
//! name an app and a small quota that holds for every user who has not
//! decided otherwise (`setDefault`): the dock's own few settings are then
//! written with no question. WHO STILL NEEDS IT after #2624: an app
//! nobody adds. The dock (`home`) is no app of the store, and a
//! PRE-ADDED app (`profiles`) is in every dock with no `add` and so no
//! transaction to carry a grant. It is shown in the file manager like any
//! grant and the user ends it like any grant (`revoke` writes the user's
//! own row with `ended`), or sets a quota of their own (`grant`). The
//! book's `AppGrant` row is unchanged; a default is a row of another
//! table, and "ended" a third.

use crate::store;
use crate::tables::*;
use psibase::{AccountNumber, Table};

/// The folder of an account's top folder that is kept for apps.
pub const APPS: &str = "apps";
/// The most bytes a quota may name (a guard against a slip of the hand,
/// not a policy: 1 TiB).
pub const MAX_QUOTA: u64 = 1 << 40;
/// The most bytes a default grant may name: it is given with no question,
/// so it is small (1 MiB).
pub const MAX_DEFAULT_QUOTA: u64 = 1 << 20;
/// What an app is given when a person ADDS it in the app store
/// (gofractally/psibase#2624): 256 KiB of the person's files, in the
/// app's own folder, or what its listing states it needs if that is more.
/// It is what `grantFirst` gives, and the least an app whose listing
/// states a need is granted at Add ([`added_quota`]). The figure is here
/// and nowhere else: no action takes it as an argument and no host
/// checks it.
pub const ADDED_QUOTA: u64 = 262_144;

/// The bytes an added app is granted: the larger of [`ADDED_QUOTA`] and
/// what its listing states (`min`; 0: it states nothing). None: more than
/// any app may be given ([`MAX_QUOTA`]), which is all that bounds it
/// today: Files keeps NO TOTAL for a person, so there is no free space to
/// measure a grant against.
pub fn added_quota(min: u64) -> Option<u64> {
    let quota = min.max(ADDED_QUOTA);
    (quota <= MAX_QUOTA).then_some(quota)
}

fn fail(message: &str) -> ! {
    psibase::abort_message(message)
}

/// What `app` may store in `user`'s files now: the user's own grant; or,
/// where the user has decided nothing, the network's default for that
/// app. None: nothing.
pub fn quota_of(user: AccountNumber, app: AccountNumber) -> Option<u64> {
    if let Some(grant) = AppGrantTable::read().get_index_pk().get(&(user, app)) {
        return Some(grant.quota);
    }
    if AppEndedTable::read()
        .get_index_pk()
        .get(&(user, app))
        .is_some()
    {
        return None;
    }
    AppDefaultTable::read()
        .get_index_pk()
        .get(&app)
        .map(|default| default.quota)
}

pub fn grant(user: AccountNumber, app: AccountNumber, quota: u64) {
    if app.value == 0 {
        fail("name the app");
    }
    if quota > MAX_QUOTA {
        fail("that quota is more than any app may be given");
    }
    AppGrantTable::new()
        .put(&AppGrant { user, app, quota })
        .unwrap();
    AppEndedTable::new().erase(&(user, app));
}

/// THE FIRST GRANT of an app the account added (`grantFirst`,
/// gofractally/psibase#2624): [`ADDED_QUOTA`], given ONLY where `user`
/// has decided nothing about `app`: no grant row, no ended row, and no
/// network default in force. Anywhere else it DOES NOTHING: no error, no
/// write, no event. So it can lead every first write of an app with no
/// question (a write that leads with it is never failed by it), and it
/// can never change what the account decided: it cannot bring back a
/// grant the account ended, on any device, and it cannot cut or raise a
/// quota the account gave. The amount is this service's alone: the
/// action has no argument for it.
pub fn grant_first(user: AccountNumber, app: AccountNumber) {
    if app.value == 0 {
        fail("name the app");
    }
    if AppEndedTable::read()
        .get_index_pk()
        .get(&(user, app))
        .is_some()
        || quota_of(user, app).is_some()
    {
        return;
    }
    AppGrantTable::new()
        .put(&AppGrant {
            user,
            app,
            quota: ADDED_QUOTA,
        })
        .unwrap();
}

pub fn revoke(user: AccountNumber, app: AccountNumber) {
    AppGrantTable::new().erase(&(user, app));
    // ENDED, for every app: nothing comes back by itself. Not the
    // network's default for this app, and not the first grant of an app
    // the account added (`grant_first`): the account's own `grant` is
    // what gives it again, and clears this row.
    AppEndedTable::new().put(&AppEnded { user, app }).unwrap();
}

pub fn set_default(app: AccountNumber, quota: u64) {
    if app.value == 0 {
        fail("name the app");
    }
    if quota == 0 {
        AppDefaultTable::new().erase(&app);
        return;
    }
    if quota > MAX_DEFAULT_QUOTA {
        fail("a default grant is given with no question: at most 1,048,576 bytes");
    }
    AppDefaultTable::new()
        .put(&AppDefault { app, quota })
        .unwrap();
}

/// The bytes of everything under `apps/<app>` of `user`'s files: what the
/// folder's entry in `apps` says. One read for each of the two names.
fn used(user: AccountNumber, app: &str) -> u64 {
    store::find(crate::Wrapper::SERVICE, user, &[APPS, app]).map_or(0, |entry| entry.tsize)
}

pub fn set_app_path(
    user: AccountNumber,
    app: AccountNumber,
    path: &str,
    id: &str,
    expect: store::Expect,
) {
    let Some(quota) = quota_of(user, app) else {
        fail("that app has no grant to store in your files")
    };
    let app = app.to_string();
    let names = match crate::core::split_path(path) {
        Ok(names) => names,
        Err(fault) => fail(fault),
    };
    if names.is_empty() {
        fail("name a file or folder inside the app's folder");
    }
    let before = used(user, &app);
    let mut full = format!("/{APPS}/{app}");
    if id.is_empty() {
        if expect != store::Expect::Any {
            fail("a conditional write puts a file: it takes nothing out");
        }
        // Taking something out: nothing is made for it.
        for name in &names {
            full.push('/');
            full.push_str(name);
        }
        store::unpin(user, &full);
    } else {
        // The folders down to the file are made where they are missing:
        // an app has this one action and names paths under its own folder.
        store::ensure_folder(user, &format!("/{APPS}"));
        store::ensure_folder(user, &full);
        for (i, name) in names.iter().enumerate() {
            full.push('/');
            full.push_str(name);
            if i + 1 < names.len() {
                store::ensure_folder(user, &full);
            }
        }
        store::set_path_expecting(user, &full, id, expect);
    }
    let after = used(user, &app);
    if after > quota && after > before {
        fail("that would take the app's folder over the quota you gave it");
    }
}
