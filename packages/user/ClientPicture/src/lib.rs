//! THE ONE PLACE A CLIENT PLUGIN ANSWERS A QUERY FROM ITS PICTURE.
//!
//! A plugin that holds a picture (its service's state as the signed-in
//! account sees it, in the plugin's own memory) has a root for the fields
//! it holds, with the names, arguments and types of its query service's
//! schema. [`answer_from_picture`] runs a compiled query (pql) over that
//! root with the dispatcher the query service answers with
//! (`psio::graphql::service::answer`):
//!
//! - every field the query selects is held: the answer, in the bytes the
//!   query service would answer;
//! - a resolver was asked for what is not held and said so ([`miss`]), or
//!   the query uses a field the root does not have: nothing. The plugin
//!   then sends the WHOLE query to its query service.
//!
//! THE INVARIANT: an answer from the picture is the query service's answer
//! to the same compiled query as of the same block. A PLUGIN DOES NOT VOUCH
//! FOR ITSELF: it is its HOST that holds it to that. All a plugin does, and
//! only when its host has asked for it, is SAY what it answered: one
//! notification to the host, [`ANSWERED_METHOD`] with an [`Answered`] (the
//! query, the answer's bytes, the block the picture is at), sent after the
//! answer is made. It waits for nothing and reads nothing back.
//!
//! WHAT A HOST DOES WITH IT (in debug mode; otherwise it drops it): sends
//! the same compiled query to the plugin's query service, as the signed-in
//! account, as of that block; compares the two answers byte for byte when
//! the reply comes; says a difference loudly (the service, the account,
//! the block, the query, both answers) and counts it.
//!
//! THE SWITCH is the host's: one notification to a plugin, [`REPORT_METHOD`]
//! with one `bool`, which a plugin hands here first ([`host_message`]). A
//! host that never sends it gets no reports and pays nothing: one flag is
//! read for each local answer.

use psibase_client_plugin::{self as pcp, Incoming};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::Cell;

/// The host's notification that asks a plugin to say what it answers from
/// its picture (or to stop): its one argument is a `bool`.
pub const REPORT_METHOD: &str = "picture_report";

/// The plugin's notification to its host: an [`Answered`].
pub const ANSWERED_METHOD: &str = "answered";

/// What a plugin answered from its picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Answered {
    /// The compiled query: the body a client posts to the service's `/pql`.
    pub query: Vec<u8>,
    /// The answer the plugin gave: the bytes the service answers with.
    pub answer: Vec<u8>,
    /// The block the picture was at.
    pub block: u32,
}

thread_local! {
    static MISSED: Cell<bool> = const { Cell::new(false) };
    static REPORTS: Cell<bool> = const { Cell::new(false) };
}

/// A resolver's word that what it was asked is not held. The answer being
/// made is dropped, and the whole query goes to the query service.
pub fn miss() {
    MISSED.with(|m| m.set(true));
}

/// Whether the host asked to be told of each local answer.
pub fn reports() -> bool {
    REPORTS.with(|r| r.get())
}

/// What a reload of the module does to this crate's state.
#[doc(hidden)]
pub fn as_new() {
    MISSED.with(|m| m.set(false));
    REPORTS.with(|r| r.set(false));
}

/// A message that is this crate's to take: the host's switch. A plugin's
/// dispatcher hands every incoming message here first and goes on with its
/// own methods when this says `None`.
pub fn host_message(message: &Incoming) -> Option<pcp::Result<Vec<u8>>> {
    if message.method != REPORT_METHOD {
        return None;
    }
    // The host's to say, and nobody else's.
    if message.from != pcp::envelope::HOST {
        return Some(Err(pcp::Error::new(
            "only the host asks a plugin to report its answers",
        )));
    }
    Some(match psio::from_pssz::<(bool,)>(&message.body) {
        Ok((on,)) => {
            REPORTS.with(|r| r.set(on));
            Ok(psio::to_pssz(&()))
        }
        Err(_) => Err(pcp::Error::new("picture_report takes one bool")),
    })
}

/// The answer to a compiled query (`query`: a pql request, as it would be
/// posted to the service's `/pql`) from the picture `root` answers from,
/// which is as of `block`. `None`: the picture does not hold all the query
/// selects; send the whole query to the query service.
pub fn answer_from_picture<Q: psio::graphql::Object>(
    root: &Q,
    query: &[u8],
    block: u32,
) -> Option<Vec<u8>> {
    MISSED.with(|m| m.set(false));
    let answer = psio::graphql::service::answer(root, query, &psio::graphql::Limits::default());
    // A miss; or refused, or compiled for other definitions than the
    // root's: not this root's to answer.
    if MISSED.with(|m| m.replace(false)) || answer.first() != Some(&0) {
        return None;
    }
    if reports() {
        pcp::rt::notify(
            pcp::envelope::HOST,
            ANSWERED_METHOD,
            psio::to_pssz(&Answered {
                query: query.to_vec(),
                answer: answer.clone(),
                block,
            }),
        );
    }
    Some(answer)
}
