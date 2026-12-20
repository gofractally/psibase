//! The plugin's live schema (`chat_client_api::live`), answered from what
//! the engine holds in memory and from nothing else. A resolver never
//! waits, asks nobody and does nothing. When an open query is run again
//! is [`crate::live`].

use crate::api::live::{DEFAULT_PAGE, LOCKED, MAX_PAGE, NOT_A_CURSOR};
use crate::api::{ConvLine, Status};
use crate::engine::{self, hex, with};
use crate::store::{code, ConvRow};
use chat_core::Id;
use psio::graphql::Connection;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

/// A conversation's place in the order of the lists: the list it is in
/// (false: the conversations; true: the requests), the time its last line
/// says, turned over so that the latest stands first, and its id.
type Place = (bool, u64, Id);

fn place_of(row: &ConvRow) -> Place {
    (row.request, !row.last_at_ms, row.id)
}

/// A place as a cursor says it: the time and the conversation, 48 hex digits.
fn cursor_of(place: &Place) -> String {
    let mut bytes = (!place.1).to_be_bytes().to_vec();
    bytes.extend_from_slice(&place.2);
    hex(&bytes)
}

/// The place a cursor says, in the list `request`.
fn place_at(request: bool, cursor: &str) -> Result<Place, String> {
    let bytes: [u8; 24] = psio::hex::from_hex(cursor)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| NOT_A_CURSOR.to_string())?;
    let (mut at, mut conv) = ([0; 8], [0; 16]);
    at.copy_from_slice(&bytes[..8]);
    conv.copy_from_slice(&bytes[8..]);
    Ok((request, !u64::from_be_bytes(at), conv))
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
    order: BTreeSet<Place>,
    /// Where each conversation stands in `order`.
    at: BTreeMap<Id, Place>,
}

impl Lists {
    fn put(&mut self, row: &ConvRow) {
        let place = place_of(row);
        self.order.insert(place);
        self.at.insert(row.id, place);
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
}

impl Root {
    pub fn new(user: String, device: Option<String>) -> Root {
        Root {
            user,
            device,
            wants_device: Cell::new(false),
            pending: Cell::new(false),
        }
    }

    /// Whether the seed that is open here is the signed-in account's:
    /// what is held is that account's.
    fn open() -> bool {
        with(|core| core.owned == Some(core.me))
    }

    /// One page of the list `request`, from the order.
    fn page(
        &self,
        request: bool,
        first: Option<i32>,
        after: Option<String>,
    ) -> Result<Connection<ConvLine>, String> {
        if !Root::open() {
            return Err(LOCKED.to_string());
        }
        let size = first.map_or(DEFAULT_PAGE, |first| (first.max(0) as usize).min(MAX_PAGE));
        let from = match &after {
            Some(cursor) => Bound::Excluded(place_at(request, cursor)?),
            None => Bound::Included((request, 0, [0; 16])),
        };
        let to = Bound::Included((request, u64::MAX, [0xff; 16]));
        let (rows, more, sending) = with(|core| {
            core.lists.settle(&core.convs, crate::live::moved());
            let mut places = core.lists.order.range((from, to));
            let page: Vec<Place> = places.by_ref().take(size).copied().collect();
            let more = places.next().is_some();
            let mut sending = false;
            let rows: Vec<(String, ConvLine)> = page
                .iter()
                .filter_map(|place| Some((place, core.convs.get(&place.2)?)))
                .map(|(place, row)| {
                    sending |= core
                        .outbox
                        .values()
                        .any(|out| out.conv == row.id && out.state == code::SENDING);
                    (cursor_of(place), crate::conv_line(core, row))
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
        let (mine, held) = with(|core| {
            (
                core.owned.map(|owner| owner == core.me),
                crate::status_of(core, &self.user),
            )
        });
        let mut status = match mine {
            Some(true) => return held,
            // (A seed is open and it is another account's: of this one nothing is known but who it is.)
            Some(false) => Status {
                user: held.user,
                introducer: held.introducer,
                ..Status::default()
            },
            // (No seed is open: what is said is what a locked device knows.)
            None => held,
        };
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
        after: Option<String>,
    ) -> Result<Connection<ConvLine>, String> {
        self.page(false, first, after)
    }

    /// The conversations of somebody the person has not accepted, in the
    /// same order and by the same pages as `conversations`. One that is
    /// accepted is in `conversations` from then on; one that is declined
    /// is in neither. Fails with `locked` as `conversations` does.
    fn requests(
        &self,
        first: Option<i32>,
        after: Option<String>,
    ) -> Result<Connection<ConvLine>, String> {
        self.page(true, first, after)
    }

    /// The accounts that knocked since the plugin started: each wants to
    /// write to the person, who has no chat key yet. Answered also before
    /// the seed is open.
    fn knocks(&self) -> Vec<String> {
        with(|core| core.knocks.iter().map(|from| engine::name(*from)).collect())
    }
}
