//! The plugin's live schema (`chat_client_api::live`), answered from what
//! the engine holds in memory and from nothing else. A resolver never
//! waits, asks nobody and does nothing. When an open query is run again
//! is [`crate::live`].

use crate::api::live::{Place, DEFAULT_PAGE, LOCKED, MAX_PAGE, TOO_MUCH};
use crate::api::{self, ConvInfo, ConvLine, MessageLine, Status};
use crate::engine::{self, with};
use crate::store::{code, ChunkRow, ConvRow, CHUNK};
use chat_core::Id;
use psibase_client_plugin::names::kept;
use psio::graphql::{Connection, Edge, PageInfo};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::rc::Rc;

/// Where a conversation stands in the order of the lists: the list it is
/// in (false: the conversations; true: the requests), the time its last
/// line says, turned over so that the latest stands first, and its id.
type Spot = (bool, u64, Id);

fn spot_of(row: &ConvRow) -> Spot {
    (row.request, !row.last_at_ms, row.id)
}

/// A spot as a cursor says it: the time and the conversation, and not the
/// list.
fn cursor_of(spot: &Spot) -> Place {
    Place::new(!spot.1, spot.2)
}

/// The spot a cursor says, in the list `request`: a place of one list is
/// a place of the other.
fn spot_at(request: bool, cursor: &Place) -> Spot {
    (request, !cursor.at_ms(), cursor.conv())
}

/// THE TWO LISTS IN THEIR ORDER, so that a page is a range and not a sort
/// of every conversation. It is put right from the conversations a view
/// was told to read again ([`crate::live::touched`]): each is taken out of
/// its old place and put where its row says now. It is made from all the
/// rows once, the first time a list is asked after the seed was opened
/// (`unlock` makes the engine's memory anew, and this with it).
#[derive(Default)]
pub struct Lists {
    made: bool,
    order: BTreeSet<Spot>,
    /// Where each conversation stands in `order`.
    at: BTreeMap<Id, Spot>,
}

impl Lists {
    fn put(&mut self, row: &ConvRow) {
        let spot = spot_of(row);
        self.order.insert(spot);
        self.at.insert(row.id, spot);
    }

    /// Puts the order right: `moved` are the conversations that were
    /// touched since it last was.
    fn settle(&mut self, convs: &BTreeMap<Id, ConvRow>, moved: BTreeSet<Id>) {
        if !self.made {
            self.made = true;
            convs.values().for_each(|row| self.put(row));
            return;
        }
        for conv in moved {
            if let Some(old) = self.at.remove(&conv) {
                self.order.remove(&old);
            }
            if let Some(row) = convs.get(&conv) {
                self.put(row);
            }
        }
    }
}

/// WHAT ONE OPEN QUERY READ OF THE STORE, kept between its evaluations:
/// the chunks of the lines it shows. A conversation's chunks stand for as
/// long as no view was told to read THAT conversation again
/// ([`crate::live::count_of`]): a change anywhere else reads nothing of
/// them, and a change in it reads again the chunks the query shows.
#[derive(Default)]
pub struct Reader {
    /// The engine's memory they were read under (`Core::epoch`): `unlock`
    /// makes that anew, and for another account perhaps.
    epoch: u64,
    /// Of each conversation: the count it stood at, and its chunks by number.
    convs: BTreeMap<Id, (u64, BTreeMap<u32, ChunkRow>)>,
}

impl Reader {
    /// Lets go of what was read of every conversation that changed since.
    pub fn look(&mut self) {
        let epoch = with(|core| core.epoch);
        if std::mem::replace(&mut self.epoch, epoch) != epoch {
            self.convs.clear();
        }
        self.convs
            .retain(|conv, held| held.0 == crate::live::count_of(conv));
    }

    /// The chunk `n` of `conv`, read while the conversation stood at
    /// `count`. Beside chunks that were read at an earlier count it stands
    /// at theirs: old with them.
    pub fn keep(&mut self, conv: Id, count: u64, n: u32, chunk: ChunkRow) {
        self.convs
            .entry(conv)
            .or_insert_with(|| (count, BTreeMap::new()))
            .1
            .insert(n, chunk);
    }

    fn chunk(&self, conv: &Id, n: u32) -> Option<&ChunkRow> {
        self.convs.get(conv)?.1.get(&n)
    }
}

/// A field of the root as a query asks for it: its name and its arguments.
/// (`status` and `knocks` are not among them: they are answered whatever
/// else is.)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    /// A page of a list (true: `requests`): `first`, and the time and the
    /// conversation `after` says.
    Page(bool, Option<i32>, Option<(u64, Id)>),
    /// `conversation`: the conversation.
    Conversation(String),
    /// `messages`: the conversation, `last`, `before`.
    Messages(String, Option<i32>, Option<u32>),
}

pub struct Root {
    /// Who is signed in.
    user: String,
    /// The device's id as this device's table has it, for `status` where
    /// the seed is not open. None: not read (a resolver that needs it
    /// says so, in `wants_device`).
    device: Option<String>,
    pub wants_device: Cell<bool>,
    /// Whether the answer includes what is on its way to the chain.
    pub pending: Cell<bool>,
    /// What this query read of the store.
    reader: Rc<RefCell<Reader>>,
    /// The chunks (conversation, number) a resolver needs and `reader`
    /// does not have: the evaluation reads them and runs the query again.
    pub wanted: RefCell<BTreeSet<(Id, u32)>>,
    /// The fields that are not answered: with them the answer is more than
    /// one item carries ([`TOO_MUCH`]).
    refused: BTreeSet<Asked>,
    /// Some: every field but this one is not answered (how much of an
    /// answer is one field's).
    only: Option<Asked>,
    /// The fields that were asked for and are answered.
    pub asked: RefCell<BTreeSet<Asked>>,
}

impl Root {
    /// The root for the account `user`, without the fields `refused`.
    pub fn new(
        user: String,
        device: Option<String>,
        reader: Rc<RefCell<Reader>>,
        refused: BTreeSet<Asked>,
    ) -> Root {
        Root {
            user,
            device,
            wants_device: Cell::new(false),
            pending: Cell::new(false),
            reader,
            wanted: RefCell::new(BTreeSet::new()),
            refused,
            only: None,
            asked: RefCell::new(BTreeSet::new()),
        }
    }

    /// The root that answers the field `one` and no other.
    pub fn only(
        user: String,
        device: Option<String>,
        reader: Rc<RefCell<Reader>>,
        one: Asked,
    ) -> Root {
        Root {
            only: Some(one),
            ..Root::new(user, device, reader, BTreeSet::new())
        }
    }

    /// A field is asked for: whether it is answered at all. (Where the
    /// seed is not open it fails as locked, and is no field to measure.)
    fn ask(&self, what: Asked) -> Result<(), String> {
        if !Root::open() {
            return Err(LOCKED.to_string());
        }
        let refused = match &self.only {
            Some(one) => *one != what,
            None => self.refused.contains(&what),
        };
        if refused {
            return Err(TOO_MUCH.to_string());
        }
        self.asked.borrow_mut().insert(what);
        Ok(())
    }

    /// Whether a seed is open here. It is the signed-in account's then:
    /// another's is dropped when this one signs in.
    fn open() -> bool {
        with(|core| core.identity.is_some())
    }

    /// One page of the list `request`, from the order.
    fn page(
        &self,
        request: bool,
        first: Option<i32>,
        after: Option<Place>,
    ) -> Result<Connection<ConvLine, Place>, String> {
        self.ask(Asked::Page(
            request,
            first,
            after.as_ref().map(|place| (place.at_ms(), place.conv())),
        ))?;
        let size = first.map_or(DEFAULT_PAGE, |first| (first.max(0) as usize).min(MAX_PAGE));
        let from = match &after {
            Some(cursor) => Bound::Excluded(spot_at(request, cursor)),
            None => Bound::Included((request, 0, [0; 16])),
        };
        let to = Bound::Included((request, u64::MAX, [0xff; 16]));
        let (rows, more, sending) = with(|core| {
            core.lists.settle(&core.convs, crate::live::moved());
            let mut spots = core.lists.order.range((from, to));
            let page: Vec<Spot> = spots.by_ref().take(size).copied().collect();
            let more = spots.next().is_some();
            let mut sending = false;
            let rows: Vec<(Place, ConvLine)> = page
                .iter()
                .filter_map(|spot| Some((spot, core.convs.get(&spot.2)?)))
                .map(|(spot, row)| {
                    sending |= core
                        .outbox
                        .values()
                        .any(|out| out.conv == row.id && out.state == code::SENDING);
                    (cursor_of(spot), crate::conv_line(core, row, kept::written))
                })
                .collect();
            (rows, more, sending)
        });
        if sending {
            self.pending.set(true);
        }
        Ok(Connection::new(rows, after.is_some(), more))
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how it
// is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// Who is signed in, and how the account's chat identity stands on
    /// this device and on the chain. Answered also before the seed is open.
    fn status(&self) -> Status {
        let (mine, mut status) =
            with(|core| (core.identity.is_some(), crate::status_of(core, &self.user)));
        // (The seed that is open is the account's: all of it is in memory.)
        if mine {
            return status;
        }
        // (No seed is open, or another account's was, of which `status_of` says nothing: the device's
        // id is the one this device keeps for the account that is signed in.)
        match &self.device {
            Some(device) => status.device = device.clone(),
            None => self.wants_device.set(true),
        }
        status
    }

    /// The conversations the person accepted or began, the one whose last
    /// line says the latest time first: `first` of them (at most 100; 30
    /// where it is not given) after the place `after` (a cursor of this
    /// list or of `requests`; not given: from the beginning). Fails with
    /// `locked` while the account's seed is not open on this device.
    fn conversations(
        &self,
        first: Option<i32>,
        after: Option<Place>,
    ) -> Result<Connection<ConvLine, Place>, String> {
        self.page(false, first, after)
    }

    /// The conversations of somebody the person has not accepted, in the
    /// same order and by the same pages as `conversations`. One that is
    /// accepted is in `conversations` from then on; one that is declined
    /// is in neither. Fails with `locked` as `conversations` does.
    fn requests(
        &self,
        first: Option<i32>,
        after: Option<Place>,
    ) -> Result<Connection<ConvLine, Place>, String> {
        self.page(true, first, after)
    }

    /// One conversation: who is in it and how it stands, from what the
    /// plugin holds. A member's name and picture are what Profiles last
    /// said of the account, however long ago (the view says `opened` when
    /// it opens a conversation, and what that brings is answered here).
    /// Null: there is no such conversation. Fails with `locked` as
    /// `conversations` does.
    fn conversation(&self, conv: String) -> Result<Option<ConvInfo>, String> {
        self.ask(Asked::Conversation(conv.clone()))?;
        let Some((id, row)) = crate::held_conv(&conv) else {
            return Ok(None);
        };
        Ok(Some(crate::conv_info(
            conv,
            &id,
            &row,
            |account| {
                with(|core| core.names.get(account).cloned())
                    .map(|held| (held.0, held.1))
                    .unwrap_or_default()
            },
            kept::written,
        )))
    }

    /// The lines of one conversation, the oldest first: the `last` of
    /// them (at most 100; 30 where it is not given) before the line whose
    /// number is `before` (not given, or past the newest line: the
    /// newest). A cursor is a line's number in its conversation; a line
    /// that was deleted for the user keeps its number and is not among
    /// the lines. Null: there is no such conversation. Fails with
    /// `locked` as `conversations` does.
    fn messages(
        &self,
        conv: String,
        last: Option<i32>,
        before: Option<u32>,
    ) -> Result<Option<Connection<MessageLine, u32>>, String> {
        self.ask(Asked::Messages(conv.clone(), last, before))?;
        let Some((id, row)) = crate::held_conv(&conv) else {
            return Ok(None);
        };
        let size = last.map_or(DEFAULT_PAGE, |last| (last.max(0) as usize).min(MAX_PAGE)) as u32;
        let end = before.map_or(row.count, |seq| seq.min(row.count));
        let start = end.saturating_sub(size);
        let page_info = PageInfo {
            has_previous_page: start > 0,
            has_next_page: end < row.count,
            start_cursor: (start < end).then_some(start),
            end_cursor: (start < end).then(|| end - 1),
        };
        // THE CHUNKS OF THESE LINES are the store's. What this query has not read of them is noted,
        // and the query is run again when it has been.
        let reader = self.reader.borrow();
        let missing: Vec<(Id, u32)> = (start..end)
            .map(|seq| seq / CHUNK)
            .filter(|n| reader.chunk(&id, *n).is_none())
            .map(|n| (id, n))
            .collect();
        if !missing.is_empty() {
            self.wanted.borrow_mut().extend(missing);
            return Ok(Some(Connection {
                edges: Vec::new(),
                page_info,
            }));
        }
        let me = with(|core| core.me);
        let edges: Vec<Edge<MessageLine, u32>> = (start..end)
            .filter_map(|seq| {
                // (What was deleted for the user keeps its number and is not a line.)
                let msg = reader
                    .chunk(&id, seq / CHUNK)?
                    .messages
                    .get((seq % CHUNK) as usize)
                    .filter(|msg| !msg.deleted)?;
                let node = crate::message_line(
                    msg.clone(),
                    engine::time_of(&id, msg),
                    me,
                    row.request,
                    kept::written,
                );
                Some(Edge { node, cursor: seq })
            })
            .collect();
        if edges
            .iter()
            .any(|edge| edge.node.state == api::state::SENDING)
        {
            self.pending.set(true);
        }
        Ok(Some(Connection { edges, page_info }))
    }

    /// The accounts that knocked since the plugin started: each wants to
    /// write to the person, who has no chat key yet. Answered also before
    /// the seed is open.
    fn knocks(&self) -> Vec<String> {
        engine::knocks_of_me(kept::written)
    }
}
