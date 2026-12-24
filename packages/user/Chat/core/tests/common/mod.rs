#![allow(dead_code)]
use chat_core::clear::ClearError;
use chat_core::group::Group;
use chat_core::keys::{Identity, Key, PinnedKey};
use chat_core::receive::{Lookup, Membership};
use chat_core::room::{
    judge_line, judge_note, Arrival, Dropped, Judged, Rate, Reception, Room, Standing,
};
use chat_core::wire::{Account, Body, Message, RoomLine, RoomName, RoomNote, Text};
use chat_core::Id;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

pub const CHAIN: &[u8] = b"chat test chain";

pub struct Who {
    pub account: Account,
    pub version: u32,
    pub id: Identity,
}

impl Who {
    pub fn pin(&self) -> PinnedKey {
        self.id.pinned(self.account, self.version)
    }
}

/// A person: seed [n; 32], account 1000 + n, key version 1.
pub fn who(n: u8) -> Who {
    Who {
        account: 1000 + n as u64,
        version: 1,
        id: Identity::from_seed(&[n; 32], CHAIN),
    }
}

pub fn rnd(n: u8) -> [u8; 64] {
    let mut r = [n; 64];
    for (i, b) in r.iter_mut().enumerate() {
        *b = b.wrapping_mul(31).wrapping_add(i as u8);
    }
    r
}

pub fn text(conv: Id, id: u8, s: &str) -> Message {
    Message {
        id: [id; 16],
        conv,
        sent_ms: 1_700_000_000_000 + id as u64,
        body: Body::Text(Text {
            text: s.to_string(),
            reply_to: None,
            attachments: vec![],
        }),
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A device's view: the keys it pinned, the groups it has, the ids it saw.
#[derive(Default)]
pub struct World {
    pub pins: HashMap<Account, PinnedKey>,
    pub groups: HashMap<Id, Group>,
    pub seen: RefCell<HashSet<(Account, Id)>>,
}

impl World {
    pub fn knowing(people: &[&Who]) -> World {
        let mut w = World::default();
        for p in people {
            w.pins.insert(p.account, p.pin());
        }
        w
    }
    pub fn key_of(&self) -> impl Fn(Account, u32) -> Option<Key> + '_ {
        |a, v| self.pins.get(&a).filter(|p| p.version == v).map(|p| p.sign)
    }
}

impl Lookup for World {
    fn pin(&self, account: Account) -> Option<PinnedKey> {
        self.pins.get(&account).copied()
    }
    fn membership(&self, conv: &Id, account: Account) -> Membership {
        match self.groups.get(conv) {
            Some(g) => Membership::Group(g.is_member(account)),
            None => Membership::Unknown,
        }
    }
    fn seen(&self, from: Account, id: &Id) -> bool {
        self.seen.borrow().contains(&(from, *id))
    }
}

/// This text as a room's name, whether it may be one or not: what a
/// device may be handed off the wire. (Kept for the test's whole run.)
pub fn named(text: &str) -> &'static RoomName {
    Box::leak(Box::new(RoomName(psio::pssz::BoundedString(
        text.to_string(),
    ))))
}

/// What a device knows when nothing but the signature can be wrong: the
/// room is the one named, the writer a member with every right, the time
/// the line's own, and it comes as history, not seen before.
fn willing<'a>(room: &'a RoomName, key: &'a PinnedKey, now_ms: u64) -> Reception<'a> {
    Reception {
        room: Room {
            name: room,
            admins_only: false,
            wait_ms: 0,
            timer: 0,
        },
        key,
        standing: Standing {
            member: true,
            joined_ms: 0,
            removed: false,
            rights: u32::MAX,
        },
        arrival: Arrival::History,
        now_ms,
        seen: false,
        rate: Rate::default(),
    }
}

fn believed(judged: Judged) -> Result<(), Dropped> {
    match judged {
        Judged::Accepted(_) => Ok(()),
        Judged::Dropped(why) => Err(why),
    }
}

/// What the judge, the one door to a room line's signature, says of a line
/// where nothing but its signature can be wrong.
pub fn line_believed(line: &RoomLine, key: &PinnedKey) -> Result<(), Dropped> {
    believed(judge_line(
        line,
        &willing(&line.line.room, key, line.line.at_ms),
    ))
}

/// The same of a note.
pub fn note_believed(note: &RoomNote, key: &PinnedKey) -> Result<(), Dropped> {
    believed(judge_note(
        note,
        &willing(&note.note.room, key, note.note.at_ms),
    ))
}

/// The judge's word for what is not its author's.
pub fn unsigned(why: ClearError) -> Result<(), Dropped> {
    Err(Dropped::Unsigned(why))
}

/// A frame of a verified direct channel: an envelope of Chat's schema.
pub use chat_core::schema::ChatWire as Frame;

/// Opens what a verified direct channel carried.
pub fn open_frame(bytes: &[u8]) -> Result<Frame, chat_core::wire::WireError> {
    use chat_core::schema::{open, Carrier, Refused};
    match open(Carrier::Channel, bytes) {
        Ok((frame, _)) => Ok(frame),
        Err(Refused::TooLarge) => Err(chat_core::wire::WireError::TooLarge),
        Err(_) => Err(chat_core::wire::WireError::Malformed),
    }
}
