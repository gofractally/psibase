//! CHAT'S BADGE, in the one form every app says its badge in
//! (`psibase_client_plugin::badge`): how many conversations hold something
//! the person has not viewed, and what Chat would tell them now.
//!
//! - `count`: THE CONVERSATIONS that hold something unread, each ONE
//!   however many messages it holds. A message request is one from when it
//!   comes until it is accepted or declined (a view does not mark a request
//!   read by showing it). Not the number of messages: the list and the card
//!   keep theirs.
//! - A NOTICE for each such conversation, about ONE line of it
//!   ([`line_of`]): its newest unread one. `title`: the conversation as the
//!   list names it. `text`: the line's first line, or what it is ("Picture",
//!   "Attachment", "Missed call"); of a request never its words: "Message
//!   request". `path`: the conversation, `/c/<conv>`.
//! - `id` and `at` are FROM THE LINE ITSELF: the time it says (its
//!   author's word: a message is sealed mail, and whichever way it came,
//!   the chain's mailbox, a channel or another device of the account, this
//!   is all of its place that is the same on every device) and its id
//!   ([`notice_id`]). Never this device's clock, and so not the moment the
//!   line stands at in its conversation (`chat_core::order`), which is.
//! - WHAT THE PLUGIN KNOWS: while the seed that is open on this device is
//!   not the signed-in account's (none is, or another account's), nothing:
//!   0 and no notices.
//!
//! THE KEEPER (`badge::say`) is handed the value WHEREVER SOMETHING OF A
//! CONVERSATION IS ANOTHER (`engine::changed`: something came, something was read, a
//! request was accepted or declined, the seed was opened), and when an
//! account is signed in. Nothing here reads a clock or starts a timer: the
//! value is as of what the plugin was last handed.

use crate::engine::{self, hex, lock, with};
use crate::store::{code, ChunkRow, ConvRow, Msg, CHUNK};
use chat_core::wire::Account;
use chat_core::{Id, Identity};
use psibase_client_plugin::badge::{self, Badge, Notice};
use psibase_client_plugin::names::kept;
use psibase_client_plugin::{self as pcp, host, Result};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

/// What a notice says of a request, whatever was written in it.
pub const REQUEST: &str = "Message request";
/// What a notice says of a message that is a picture and no words.
pub const PICTURE: &str = "Picture";
/// The same, of a file that is no picture.
pub const ATTACHMENT: &str = "Attachment";
/// What a notice says of a call that was missed.
pub const MISSED: &str = "Missed call";

/// The line a conversation's notice is about: what the notice takes of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub id: Id,
    /// The time the line says.
    pub sent_ms: u64,
    /// What it says, in a line.
    pub words: String,
}

/// Whether a conversation holds something for the person: it is one of the count.
fn waits(row: &ConvRow) -> bool {
    row.request || row.unread > 0
}

/// A NOTICE'S ID, FROM THE LINE ITSELF: the time the line says in
/// milliseconds (44 bits: to the year 2527, and a later time is that), then
/// the first 20 bits of the line's id, so that two lines of one millisecond
/// are two notices. A line that says a later time has a greater id.
pub fn notice_id(sent_ms: u64, id: &Id) -> u64 {
    const TIME_MAX: u64 = (1 << 44) - 1;
    let low = (u64::from(id[0]) << 12) | (u64::from(id[1]) << 4) | (u64::from(id[2]) >> 4);
    (sent_ms.min(TIME_MAX) << 20) | low
}

/// What a line says, in a line: the first line of its text that has
/// anything in it; with no words, what it is.
fn words_of(msg: &Msg) -> String {
    if msg.kind == code::MISSED {
        return MISSED.to_string();
    }
    match msg
        .text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
    {
        Some(line) => engine::preview(line),
        None if msg.attachments.is_empty() => String::new(),
        None if msg.attachments.iter().all(|a| a.mime.starts_with("image/")) => PICTURE.to_string(),
        None => ATTACHMENT.to_string(),
    }
}

/// THE LINE A CONVERSATION'S NOTICE IS ABOUT: of its unread lines (the
/// texts and missed calls of others that have no `seen/` entry, as
/// `engine::recount_unread` counts them, among the newest
/// [`engine::UNREAD_WINDOW`]) the one that says the latest time, then the
/// greatest id. So a newer message takes the notice over with a greater
/// id, and one that comes late and says an earlier time does not. A
/// REQUEST THAT HOLDS NO UNREAD LINE (the person was put into a group, and
/// nobody has written in it): the last line of the group's log that another
/// account made. Under the lock.
async fn line_of(identity: &Identity, conv: &Id) -> Result<Option<Line>> {
    let Some((count, unread, request, me)) = with(|core| {
        core.convs
            .get(conv)
            .map(|row| (row.count, row.unread, row.request, core.me))
    }) else {
        return Ok(None);
    };
    let mut newest: Option<Msg> = None;
    let mut made: Option<Msg> = None;
    let mut found = 0;
    let mut chunk = (u32::MAX, ChunkRow::default());
    for seq in (count.saturating_sub(engine::UNREAD_WINDOW)..count).rev() {
        // (From the end, until every unread line was met; where there is none, until what made the request was.)
        if found == unread && (unread != 0 || made.is_some()) {
            break;
        }
        if chunk.0 != seq / CHUNK {
            chunk = (
                seq / CHUNK,
                engine::read_chunk(identity, conv, seq / CHUNK).await?,
            );
        }
        let Some(msg) = chunk
            .1
            .messages
            .get((seq % CHUNK) as usize)
            .filter(|msg| msg.from != me && !msg.deleted)
        else {
            continue;
        };
        match msg.kind {
            code::TEXT | code::MISSED => {
                if with(|core| core.flag(&engine::seen_key(conv, &msg.id))) {
                    continue;
                }
                found += 1;
                if newest
                    .as_ref()
                    .is_none_or(|held| (held.sent_ms, held.id) < (msg.sent_ms, msg.id))
                {
                    newest = Some(msg.clone());
                }
            }
            // (The first met from the end: the look stops at it where nothing is unread.)
            code::GROUP if request => made = Some(msg.clone()),
            _ => {}
        }
    }
    Ok(newest.or(made).map(|msg| Line {
        id: msg.id,
        sent_ms: msg.sent_ms,
        words: words_of(&msg),
    }))
}

/// THE BADGE AS IT IS NOW, and the account it is of. Under the lock.
pub async fn now() -> Result<(String, Badge)> {
    let user = host::user();
    // What the plugin KNOWS of this account: nothing, while no seed is open here. (One that is open is this
    // account's: another's is dropped when this one signs in, `engine::drop_anothers`.)
    let Some(identity) = with(|core| core.identity.clone()) else {
        return Ok((user, Badge::default()));
    };
    let touched = TOUCHED.take();
    let waiting: Vec<Id> = with(|core| {
        // (What was looked up stands for the conversations that have not changed since.)
        core.noticed.retain(|conv, _| !touched.contains(conv));
        core.convs
            .values()
            .filter(|row| waits(row))
            .map(|row| row.id)
            .collect()
    });
    // A CONVERSATION OF TWO IS CALLED BY THE OTHER ACCOUNT, by its name (the names every plugin keeps,
    // `psibase_client_plugin::names::kept`): the host is asked for the names of those that need asking,
    // together, before any is worded. (A group's row has no other account: nobody, 0, which is asked of
    // no host.)
    let others: Vec<Account> = with(|core| {
        waiting
            .iter()
            .filter_map(|conv| core.convs.get(conv))
            .map(|row| row.peer)
            .collect()
    });
    kept::learn_of(others).await?;
    let mut notices: Vec<Notice> = Vec::new();
    for conv in &waiting {
        let line = match with(|core| core.noticed.get(conv).cloned()) {
            Some(line) => line,
            None => {
                let line = line_of(&identity, conv).await?;
                with(|core| core.noticed.insert(*conv, line.clone()));
                line
            }
        };
        let notice = with(|core| {
            let (row, line) = (core.convs.get(conv)?, line?);
            Some(Notice {
                id: notice_id(line.sent_ms, &line.id),
                title: crate::title_of(core.me, row, kept::written),
                text: if row.request {
                    REQUEST.to_string()
                } else {
                    line.words
                },
                path: format!("/c/{}", hex(conv)),
                at: u32::try_from(line.sent_ms / 1000).unwrap_or(u32::MAX),
            })
        });
        notices.extend(notice);
    }
    // TWO NOTICES NEVER HAVE ONE ID: the form refuses such a value whole, and whoever writes in two of the
    // person's conversations chooses both lines' times and ids. Of two that would, the same one stays on
    // every device.
    notices.sort_by(|a, b| b.id.cmp(&a.id).then_with(|| a.path.cmp(&b.path)));
    notices.dedup_by_key(|notice| notice.id);
    Ok((user, Badge::of(waiting.len() as u32, notices)?))
}

thread_local! {
    /// A look at the badge was asked for and has not begun.
    static DUE: Cell<bool> = const { Cell::new(false) };
    /// The conversations that changed since the badge was last looked at.
    static TOUCHED: RefCell<BTreeSet<Id>> = const { RefCell::new(BTreeSet::new()) };
}

/// THE BADGE MAY BE ANOTHER NOW: it is looked at once whoever changes the
/// store is done (however many changes asked meanwhile), and the keeper is
/// handed the value, which it says to the views only where it is another
/// than the account was last told.
pub fn look() {
    if DUE.replace(true) {
        return;
    }
    pcp::spawn(async {
        let _guard = lock().await;
        // (What changes from here on is looked at again.)
        DUE.set(false);
        let (of, value) = now().await?;
        badge::say(&of, &value);
        Ok(())
    });
}

/// A view was told to read a conversation again (zero: the list, which
/// is no line of any): what was looked up of it is void, and the badge is
/// looked at again.
pub fn touched(conv: &Id) {
    TOUCHED.with(|touched| touched.borrow_mut().insert(*conv));
    look();
}
