//! LIVE QUERIES (`live(query)`): WHEN an open query is answered again, and
//! what is read for it. What it is answered from is [`crate::query`].
//!
//! ONE SIGNAL wakes every open query, and each is evaluated again; the
//! library sends an item only where the answer is another
//! (`psibase_client_plugin::live::serve`). It is notified ([`say`])
//! wherever what is held becomes another:
//!
//! - the person wrote, or took out what was past a limit (`change`,
//!   `change_direct`, `free_space`): where a view is told `changed`;
//! - a read found something new in a team's files or in a direct
//!   conversation's (`read_team`, `read_conversation_direct`): at
//!   `refresh`, at `heard`, and when a call or a query reads them first;
//! - the person's own record is another (`keep_own`): a line was saved, a
//!   team was made or joined;
//! - a name was read (`read_names`), the person viewed something
//!   (`mark_read`), how far they read is asked of the device again
//!   (`read_again`), another account was signed in (`signed_in`).
//!
//! NOTHING TELLS THIS PLUGIN THAT ANOTHER MEMBER'S FILE CHANGED, except a
//! teammate who is present (`heard`). So every item says `followed`
//! false, and what came meanwhile is read when the person acts or
//! navigates (`refresh`). Nothing here reads a clock or starts a timer,
//! and nothing is read because time passed.
//!
//! WHAT A QUERY LACKS IS READ ONCE, HERE ([`evaluate`]): a resolver cannot
//! wait, so it notes what it needs and the plugin does not hold, that is
//! read as the call of the field's name reads it, and the query is run
//! again, until a run lacks nothing. NO ITEM IS SENT BEFORE THAT: the
//! first item is the answer, never a null and then the answer. A read
//! that fails is the failure of the fields that need it, and is not tried
//! again until a query is opened or the person acts.

use crate::api::live::{STUCK, TOO_MUCH};
use crate::query::{Asked, Lack, Root};
use psibase_client_plugin::live::{Live, MAX_ITEM_BYTES};
use psibase_client_plugin::{self as pcp, envelope, host, Error, Result, Signal};
use psio::graphql::Limits;
use std::cell::Cell;
use std::collections::BTreeSet;

thread_local! {
    /// Notified whenever what a query can select may be another.
    static CHANGED: Signal = Signal::new();
}

/// WHETHER WHAT OTHERS CHANGE ARRIVES BY ITSELF. It does not.
///
/// THE ONE PLACE WHERE THE FILE STORE'S NOTICE OF A CHANGED FOLDER WOULD
/// GO: a notice that a member's folder of this app changed would be taken
/// here, as `heard` takes a teammate's note (the team's files are read
/// again, and [`say`]), and this would say whether the store sends such
/// notices now. That notice's contract is not written yet, so there is no
/// code for it.
const FOLLOWED: bool = false;

/// What a query can select may be another now.
pub fn say() {
    let _ = CHANGED.try_with(Signal::notify_all);
}

/// Serves the live query the running task was asked: an answer now, and
/// one more whenever it is another. Only this app's own view opens one;
/// nobody need be signed in (`session` says whether somebody is).
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the app's own page"));
    }
    let changed = CHANGED.with(Signal::clone);
    let opened = Cell::new(true);
    pcp::live::serve(&changed, || evaluate(&query, opened.replace(false))).await
}

/// What an item is beside its answer, packed.
fn head() -> usize {
    psio::to_pssz(&Live::default()).len()
}

/// Whether an answer is more than one item carries. (The dispatcher stops
/// writing where it has more, and says so.)
fn too_large(answer: &[u8]) -> bool {
    let stopped = answer.split_first().is_some_and(|(refusal, why)| {
        *refusal == 1 && why == psio::graphql::exec::TOO_LARGE.0.as_bytes()
    });
    stopped || answer.len() > MAX_ITEM_BYTES - head()
}

/// The fields of a query, the one with the largest answer LAST: how much
/// each is of the answer is measured, by answering it alone.
fn by_size(query: &[u8], user: &str, fields: BTreeSet<Asked>) -> Vec<Asked> {
    let whole = Limits {
        max_response_bytes: usize::MAX,
        ..Limits::default()
    };
    let mut sized: Vec<(usize, Asked)> = fields
        .into_iter()
        .map(|one| {
            let root = Root::only(user, one.clone());
            (
                psio::graphql::service::answer(&root, query, &whole).len(),
                one,
            )
        })
        .collect();
    // (By size, then by the field itself: the same order whenever it is asked.)
    sized.sort();
    sized.into_iter().map(|(_, one)| one).collect()
}

/// One answer: the query run over what is held, once everything it needs
/// is (see the module). `opened`: the query was just opened.
///
/// AN ANSWER THAT IS MORE THAN ONE ITEM CARRIES is never sent, and never
/// cut: the field whose answer is the largest fails with [`TOO_MUCH`],
/// then the next largest, until what is left fits. The other fields are
/// answered whole.
async fn evaluate(query: &[u8], opened: bool) -> Result<Live> {
    if opened {
        // (What could not be read before is tried again for whoever opens a query.)
        crate::forget_failures();
    }
    let limits = Limits {
        max_response_bytes: MAX_ITEM_BYTES,
        ..Limits::default()
    };
    let whole = Limits {
        max_response_bytes: usize::MAX,
        ..Limits::default()
    };
    let mut of = host::user();
    // What this evaluation read for the query: each thing once.
    let mut given: BTreeSet<Lack> = BTreeSet::new();
    // The fields that fail since the answer is too large with them, and those that can still be made
    // to (the largest last).
    let mut refused: BTreeSet<Asked> = BTreeSet::new();
    let mut largest: Option<Vec<Asked>> = None;
    loop {
        let user = host::user();
        if user != of {
            // (Another account was signed in while something was read: the answer is that one's, and
            // nothing was read for it yet.)
            of = user.clone();
            given.clear();
            refused.clear();
            largest = None;
        }
        let root = Root::new(&user, refused.clone());
        let answer = psio::graphql::service::answer(&root, query, &limits);
        let mut lacks = root.lacks.take();
        if lacks.is_empty() {
            if !too_large(&answer) {
                return Ok(Live {
                    // (The members' files are no rows of the chain: no block is theirs.)
                    block: 0,
                    // (What the person does is held once its transaction is applied, and not before.)
                    pending: false,
                    followed: FOLLOWED,
                    answer,
                });
            }
            if largest.is_none() {
                // (Where the dispatcher stopped, the fields after that were not asked for: all of
                // them once, and what they lack is read before anything is measured.)
                let all = Root::new(&user, BTreeSet::new());
                psio::graphql::service::answer(&all, query, &whole);
                lacks = all.lacks.take();
                if lacks.is_empty() {
                    largest = Some(by_size(query, &user, all.asked.take()));
                }
            }
            if let Some(largest) = largest.as_mut() {
                match largest.pop() {
                    Some(field) => refused.insert(field),
                    // (No field is left to fail: an answer of failures alone is too large.)
                    None => return Err(Error::new(TOO_MUCH)),
                };
                continue;
            }
        }
        // A RUN IS GIVEN WHAT IT LACKED AND WAS NOT GIVEN BEFORE: each thing is read once (a read that
        // fails is kept as the fields' failure, and is no lack again). A run that lacks nothing but
        // what an earlier one was given can be given nothing: the query would be run for ever to the
        // same end, so the evaluation ENDS, failing with words a view can show (`STUCK`). Nothing
        // counts the runs.
        let mut progress = false;
        for lack in lacks {
            if given.insert(lack.clone()) {
                crate::read_lack(&user, &lack).await;
                progress = true;
            }
        }
        if !progress {
            return Err(Error::new(STUCK));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_its_answer_and_a_head_of_one_size() {
        for size in [0usize, 1, 1000] {
            let item = Live {
                block: 7,
                pending: true,
                followed: true,
                answer: vec![9; size],
            };
            assert_eq!(psio::to_pssz(&item).len(), head() + size);
        }
    }
}
