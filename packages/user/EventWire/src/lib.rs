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
/// The records are extensible: each starts with the size of its fixed
/// part, and offsets inside it count from the start of that part, so a
/// reader skips members added later.
///
/// ```text
/// u16 4            size of the fixed part: two offsets
/// u16 4            where the audience starts
/// u16              where the body starts
/// audience         u8 0, u16 2, u16 2, accounts (u64 each)   a list of readers
///                  u8 1, 32 bytes                            a key; all zero is public
/// body             u16 18, u64 service, u64 type, u16 18, data
/// ```
pub fn pack(audience: &Audience, index: u8, data: &[u8]) -> Vec<u8> {
    debug_assert!(index < 56 && data.len() <= MAX_EVENT_DATA);
    let mut w = bytes::Writer::new();
    let audience_size = match audience {
        Audience::Public => 1 + 32,
        Audience::Accounts(list) => 1 + 2 + 2 + 8 * list.len(),
    };
    w.u16(4).u16(4).u16((4 + audience_size) as u16);
    match audience {
        Audience::Public => {
            w.u8(1).hash(&[0; 32]);
        }
        Audience::Accounts(list) => {
            debug_assert!(list.len() <= MAX_READERS);
            w.u8(0).u16(2).u16(2);
            for a in list {
                w.u64(*a);
            }
        }
    }
    w.u16(18).u64(0).u64(1u64 << index).u16(18);
    w.0.extend_from_slice(data);
    w.0
}

/// Where the fixed part of an extensible record starts and how long it
/// is, having read its two-byte size.
fn fixed(record: &[u8]) -> Option<&[u8]> {
    let size = u16::from_le_bytes(record.get(..2)?.try_into().ok()?) as usize;
    record.get(2..2 + size)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// What a subscriber is sent: a packed body. Gives the emitting service,
/// which of its events it is, and the event's data.
pub fn unpack_body(body: &[u8]) -> Option<(Account, u8, &[u8])> {
    let head = fixed(body)?;
    let service = u64_at(head, 0)?;
    let ty = u64_at(head, 8)? & TYPE_MASK;
    let data_at = 2 + u16_at(head, 16)?;
    if ty.count_ones() != 1 || data_at < 2 + head.len() || data_at > body.len() {
        return None;
    }
    Some((service, ty.trailing_zeros() as u8, &body[data_at..]))
}

/// The other direction of [`pack`], for tests and for a tester's
/// `take_events`: the readers and the body of a packed event.
pub fn unpack(packed: &[u8]) -> Option<(Audience, &[u8])> {
    let head = fixed(packed)?;
    let audience_at = 2 + u16_at(head, 0)?;
    let body_at = 2 + u16_at(head, 2)?;
    if audience_at < 2 + head.len() || body_at <= audience_at || body_at > packed.len() {
        return None;
    }
    let audience = &packed[audience_at..body_at];
    let audience = match *audience.first()? {
        0 => {
            let list = &audience[1..];
            let accounts_at = 2 + u16_at(fixed(list)?, 0)?;
            let accounts = list.get(accounts_at..)?;
            if accounts.len() % 8 != 0 {
                return None;
            }
            Audience::Accounts(
                accounts
                    .chunks(8)
                    .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
                    .collect(),
            )
        }
        1 => {
            let key = audience.get(1..33)?;
            if audience.len() != 33 {
                return None;
            }
            if key.iter().any(|b| *b != 0) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_event_reads_back() {
        for audience in [
            Audience::Public,
            Audience::of(&[10, 11]),
            Audience::of(&[7]),
        ] {
            let packed = pack(&audience, 4, b"hello");
            let (readers, body) = unpack(&packed).unwrap();
            assert_eq!(readers, audience);
            // As the node sends it: the service and the kind written in.
            let mut body = body.to_vec();
            body[2..10].copy_from_slice(&99u64.to_le_bytes());
            body[17] |= 1 << 1;
            assert_eq!(unpack_body(&body), Some((99, 4, &b"hello"[..])));
            for cut in 0..20 {
                assert_eq!(unpack_body(&body[..cut]), None);
            }
        }
    }

    #[test]
    fn the_layout_is_the_node_s() {
        // psibase/UiEvent.hpp: a UiEvent to readers is
        // [u16 4][u16 4][u16 body at][00][u16 2][u16 2][accounts][body],
        // and a body is [u16 18][u64 service][u64 type][u16 18][data].
        let packed = pack(&Audience::of(&[10, 11]), 2, b"hi");
        let mut want = vec![4, 0, 4, 0, 4 + 5 + 16, 0, 0, 2, 0, 2, 0];
        want.extend(10u64.to_le_bytes());
        want.extend(11u64.to_le_bytes());
        want.extend([18, 0]);
        want.extend(0u64.to_le_bytes());
        want.extend(4u64.to_le_bytes());
        want.extend([18, 0, b'h', b'i']);
        assert_eq!(packed, want);
        let public = pack(&Audience::Public, 2, b"hi");
        assert_eq!(&public[..7], &[4, 0, 4, 0, 4 + 33, 0, 1]);
        assert_eq!(&public[7..39], &[0; 32]);
    }
}
