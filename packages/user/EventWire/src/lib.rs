//! An event and who may read it, as the bytes the node's `emitEvent` takes
//! (psibase/UiEvent.hpp, gofractally/psibase#2311). The SDK is to have a
//! helper of its own; until then every service that emits packs with this,
//! so that there is one place to replace.
//!
//! A service's event is one of at most 56 kinds, numbered from 0; the
//! number is the bit a subscription selects it by. Its `data` is whatever
//! the service and its readers agree on; [`bytes`] has a plain layout
//! (little-endian integers, a string as one length byte and its bytes).

pub mod bytes;

/// An account, as the number the chain uses for it. Zero is no account.
pub type Account = u64;
/// The sha-256 of something.
pub type Hash = [u8; 32];

/// The two kinds a service passes to `emitEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Tells a live page that something already in a table changed.
    /// Streamed and never stored.
    Ui = 0,
    /// The record a page shows and pages through.
    History = 1,
}

/// Who may read an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Audience {
    /// Anybody who can reach the node.
    Public,
    /// These accounts, at most 64. A UI event to nobody reaches no one
    /// and is kept nowhere.
    Accounts(Vec<Account>),
}

impl Audience {
    /// The listed accounts, each once, without the empty account.
    pub fn of(accounts: &[Account]) -> Audience {
        let mut list: Vec<Account> = Vec::with_capacity(accounts.len());
        for a in accounts {
            if *a != 0 && !list.contains(a) {
                list.push(*a);
            }
        }
        Audience::Accounts(list)
    }
    pub fn includes(&self, reader: Option<Account>) -> bool {
        match self {
            Audience::Public => true,
            Audience::Accounts(list) => reader.is_some_and(|r| list.contains(&r)),
        }
    }
}

/// The most `data` an event may carry, and the most readers it may name.
pub const MAX_EVENT_DATA: usize = 2048;
pub const MAX_READERS: usize = 64;
/// The low 56 bits of a body's type say which event it is; the top 8 are
/// the kind, written by the node.
pub const TYPE_MASK: u64 = (1 << 56) - 1;

/// The packed record `emitEvent` takes: the readers, then the body. The
/// node writes the emitting service and the kind bits into the body.
///
/// ```text
/// u16 4            where the audience starts
/// u16              where the body starts
/// audience         u8 0, u16 2, accounts (u64 each)     a list of readers
///                  u8 1, 32 bytes                       a key; all zero is public
/// body             u64 service, u64 type, u16 18, data
/// ```
pub fn pack(audience: &Audience, index: u8, data: &[u8]) -> Vec<u8> {
    debug_assert!(index < 56 && data.len() <= MAX_EVENT_DATA);
    let mut w = bytes::Writer::new();
    let audience_size = match audience {
        Audience::Public => 1 + 32,
        Audience::Accounts(list) => 1 + 2 + 8 * list.len(),
    };
    w.u16(4).u16((4 + audience_size) as u16);
    match audience {
        Audience::Public => {
            w.u8(1).hash(&[0; 32]);
        }
        Audience::Accounts(list) => {
            debug_assert!(list.len() <= MAX_READERS);
            w.u8(0).u16(2);
            for a in list {
                w.u64(*a);
            }
        }
    }
    w.u64(0).u64(1u64 << index).u16(18);
    w.0.extend_from_slice(data);
    w.0
}

/// What a subscriber is sent: a packed body. Gives the emitting service,
/// which of its events it is, and the event's data.
pub fn unpack_body(body: &[u8]) -> Option<(Account, u8, &[u8])> {
    let mut r = bytes::Reader(body);
    let service = r.u64()?;
    let ty = r.u64()? & TYPE_MASK;
    let offset = r.u16()? as usize;
    if ty.count_ones() != 1 || offset < 18 || offset > body.len() {
        return None;
    }
    Some((service, ty.trailing_zeros() as u8, &body[offset..]))
}

/// The other direction of [`pack`], for tests and for a tester's
/// `take_events`: the readers and the body of a packed event.
pub fn unpack(packed: &[u8]) -> Option<(Audience, &[u8])> {
    let mut r = bytes::Reader(packed);
    let audience_at = r.u16()? as usize;
    let body_at = r.u16()? as usize;
    if audience_at != 4 || body_at > packed.len() || body_at < 5 {
        return None;
    }
    let mut a = bytes::Reader(&packed[4..body_at]);
    let audience = match a.u8()? {
        0 => {
            if a.u16()? != 2 {
                return None;
            }
            let mut list = Vec::new();
            while !a.0.is_empty() {
                list.push(a.u64()?);
            }
            Audience::Accounts(list)
        }
        1 => {
            let key = a.hash()?;
            a.end()?;
            if key != [0; 32] {
                // A group key: reserved, delivered to nobody for now.
                Audience::Accounts(Vec::new())
            } else {
                Audience::Public
            }
        }
        _ => return None,
    };
    Some((audience, &packed[body_at..]))
}
