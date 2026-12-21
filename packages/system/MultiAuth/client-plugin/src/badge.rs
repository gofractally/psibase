//! SHARED ACCOUNTS' BADGE, in the one form every app says its badge in
//! (`psibase_client_plugin::badge`): how many things wait for the signed-in
//! account's own word, and one notice for each.
//!
//! - `count`: THE OPEN PROPOSALS THAT WAIT FOR THE ACCOUNT'S APPROVAL and
//!   THE INVITES TO IT THAT IT HAS NOT ANSWERED (`picture::waits`, which
//!   says the rule of each). The account is the one in use
//!   (`host::user`; under a role, the role's account). What has its
//!   approvals and only waits to be sent is not counted: anybody of the
//!   account who may send can, so it is nobody's own. Nor is a proposal
//!   that can no longer be approved: one past its `expires` by the
//!   chain's time as the plugin heard it.
//! - A NOTICE for each. `title`: the shared account's name. `text`, of a
//!   proposal: what it would send, as this plugin says an action it holds
//!   by its service and method ([`crate::sends_words`]); of an invite:
//!   [`INVITED`], the same words whoever invited. `path`: the proposal on
//!   its account's page (`/#/<account>/waiting/<proposal>`; the app's front
//!   for an account whose name the page's address does not take), and the
//!   page that lists the invites ([`INVITES_PATH`]).
//! - `id`: A PROPOSAL'S IS ITS OWN NUMBER, which the service counts up from
//!   one for every proposal it is given: a later proposal has a greater
//!   one. AN INVITE HAS NO NUMBER and nothing that says when it was made:
//!   its id is made of the account that invites ([`invite_id`]), which is
//!   the same on every device and stays while the invite is open. So the
//!   invites are not in the order they were made in.
//! - `at`: NOT KNOWN, AND SAID AS 0. Neither the service's answer nor its
//!   events say when a proposal or an invite was made (a proposal's one
//!   time is when it expires, which has not come). The time of the block
//!   an event came in is known only of what an event told, not of what
//!   the first answer held: a notice dated by it would be another once the
//!   plugin is started again. The device's clock is not read.
//!
//! WHEN IT MOVES. The value is made from the plugin's picture alone, which
//! the service's events keep (`picture`): the host signs the plugin in when
//! a view of the app or the dock opens, and from then on a proposal made, an
//! approval, a rejection, a proposal gone, an invite made or ended each
//! arrive by themselves. THE KEEPER (`badge::say`) is handed the value
//! wherever the picture says something changed (`picture::announce`): the
//! first time when the subscription that the sign-in starts is answered.
//! It tells the views only a value that differs from what the account was
//! last told.
//!
//! A PROPOSAL PAST ITS TIME LEAVES BY THE CHAIN'S TIME ALONE. An update of
//! the subscription says its block's time, and the host sends one for
//! every block, with events or none. At the first time heard that is not
//! before a counted proposal's `expires` the keeper is handed the value
//! again (`picture::heard`): the service's "expired" comes only when
//! somebody has it close such proposals, and is not waited for. Nothing
//! more is subscribed to for it, and a time that takes nothing out makes
//! no look.
//!
//! WHAT IS READ FOR IT. Nothing, while nothing is held of the account:
//! where the subscription says nothing, no badge is said until a view asks.
//! What the picture itself says it lacks (an account the person has just
//! become a member of) is read once, as for a query that is open, so that
//! the account's proposals are counted. (And one case that no host makes
//! today: an account signed in AFTER ANOTHER in one instance has no
//! subscription of its own; its picture is read for it, once.) Nothing
//! here reads a clock or starts a timer.

use crate::{names, picture};
use psibase::AccountNumber;
use psibase_client_plugin::badge::{self, Badge, Notice};
use psibase_client_plugin::{self as pcp, host, Error, Result};
use std::cell::Cell;

/// What a notice says of an invite, whoever made it.
pub const INVITED: &str = "You are invited to this shared account";

/// Where the app lists the invites to the person, each with its answers.
pub const INVITES_PATH: &str = "/new.html";

/// The bit every invite's id has. A proposal's id has it only after 2^63
/// proposals were made on the chain.
const INVITE: u64 = 1 << 63;

/// THE ID OF THE NOTICE OF AN INVITE, from the invite itself: the number of
/// the account that invites (an account invites a person once at a time),
/// with the bit no proposal's number has. That bit of an account's number
/// says only how its name is kept, so two accounts make one id only if
/// their numbers are the same but for it: of two such notices one is said
/// ([`value`]), and the count is of both.
pub fn invite_id(account: u64) -> u64 {
    INVITE | account
}

/// What a proposal would send, in a line: its one action as the plugin says
/// an action it holds no more of than the service and the method; of more
/// than one, how many and each.
fn sends(methods: &[(u64, String)]) -> String {
    let line = |(service, method): &(u64, String)| {
        crate::sends_words(AccountNumber::new(*service), method)
    };
    match methods {
        [one] => line(one),
        many => format!(
            "{} actions: {}",
            many.len(),
            many.iter().map(line).collect::<Vec<_>>().join("; ")
        ),
    }
}

/// The badge of what waits, worded: every account by its name
/// (`names::written`; whoever calls does so inside `names::worded_now`).
fn value(waits: &picture::Waits) -> Result<Badge> {
    let mut notices: Vec<Notice> = Vec::new();
    for (account, id, methods) in &waits.proposals {
        let waiting = crate::address_of(*account, "waiting");
        notices.push(Notice {
            id: *id,
            title: names::written(*account),
            text: sends(methods),
            path: if waiting.is_empty() {
                waiting
            } else {
                format!("{waiting}/{id}")
            },
            at: 0,
        });
    }
    for account in &waits.invites {
        notices.push(Notice {
            id: invite_id(*account),
            title: names::written(*account),
            text: INVITED.to_string(),
            path: INVITES_PATH.to_string(),
            at: 0,
        });
    }
    // TWO NOTICES NEVER HAVE ONE ID: the form refuses such a value whole. Of two that would, the first is
    // said, which is the same one on every device: what waits is listed by the accounts' numbers, the
    // proposals before the invites.
    notices.sort_by(|a, b| b.id.cmp(&a.id));
    notices.dedup_by_key(|notice| notice.id);
    Badge::of(
        (waits.proposals.len() + waits.invites.len()) as u32,
        notices,
    )
}

/// THE BADGE AS IT IS NOW, and the account it is of: made from the picture,
/// which is read first if it was not (`picture::ensure`: once, and the
/// subscription's own answer where one is on its way).
pub async fn now() -> Result<(String, Badge)> {
    let (user, me) = (host::user(), names::me());
    picture::ensure().await?;
    match names::worded_now(|| picture::waits(me).map(|waits| value(&waits))).await? {
        Some(value) => Ok((user, value?)),
        // (Another account was signed in while this one's was read: its own look says its own.)
        None => Err(Error::new(
            "badge: the account changed while what waits for it was read",
        )),
    }
}

thread_local! {
    /// A look at the badge was asked for and has not begun.
    static DUE: Cell<bool> = const { Cell::new(false) };
    /// A look is under way: one asked for meanwhile begins when it is done.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    /// The look that is due reads the account's picture if it is not held
    /// ([`signed_in`]).
    static READS: Cell<bool> = const { Cell::new(false) };
}

/// One look: the keeper is handed the value as it is now.
async fn one() -> Result<()> {
    let reads = READS.replace(false);
    let me = names::me();
    // Nothing is held of the account yet: it is said once it was read, and nothing is read for it here.
    if me == 0 || !(reads || picture::holds(me)) {
        return Ok(());
    }
    let (of, value) = now().await?;
    badge::say(&of, &value);
    Ok(())
}

fn due(reads: bool) {
    if reads {
        READS.set(true);
    }
    if DUE.replace(true) || LOOKING.get() {
        return;
    }
    pcp::spawn(async {
        // ONE LOOK AT A TIME, and one more for whatever asked while it was made: a look waits where the
        // host is asked for an account's name, and a second one beside it would ask for the same name.
        LOOKING.set(true);
        let mut ended = Ok(());
        while DUE.replace(false) {
            // (A look that failed says nothing. The next is made all the same.)
            ended = one().await;
        }
        LOOKING.set(false);
        ended
    });
}

/// THE BADGE MAY BE ANOTHER NOW: it is looked at once whoever changed the
/// picture is done (however many changes asked meanwhile), and the keeper
/// is handed the value, which it says to the views only where it is
/// another than the account was last told. Made from what is held; where
/// that lacks an account the person has just become a member of, the
/// picture reads it first, once (`picture::ensure`).
pub fn look() {
    due(false);
}

/// The host signed an account in. THE FIRST OF AN INSTANCE: nothing is done
/// here; the subscription that the sign-in starts says its picture, and
/// the badge is said then ([`look`]), or not at all where the node says
/// nothing. AN ACCOUNT SIGNED IN AFTER ANOTHER, in one instance: the events
/// that are followed are the other's, so its picture is read, once, and
/// its badge said.
pub fn signed_in() {
    if picture::anothers(names::me()) {
        due(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_things_that_would_have_one_id_are_one_notice_and_both_are_counted() {
        // Two accounts whose numbers are the same but for the bit that says how a name is kept.
        let readable = AccountNumber::from_exact("zzteam123").unwrap().value;
        let both = picture::Waits {
            proposals: vec![],
            invites: vec![readable, readable | INVITE],
        };
        let said = |waits: &picture::Waits| {
            value(waits)
                .ok()
                .map(|built| (built.count, built.notices.len()))
        };
        assert_eq!(said(&both), Some((2, 1)));
        // A proposal whose number had the invites' bit, another proposal, and the invite of that number.
        let both = picture::Waits {
            proposals: vec![
                (readable, invite_id(readable), vec![]),
                (readable, 5, vec![]),
            ],
            invites: vec![readable],
        };
        assert_eq!(said(&both), Some((3, 2)));
    }
}
