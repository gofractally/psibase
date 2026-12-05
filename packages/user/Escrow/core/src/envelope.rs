//! THE ENVELOPE: the escrow's record of a step that moves funds, carried
//! in the `data` of the token ledger's transfer, which is that step's one
//! event (`../DESIGN.md` section 8).
//!
//! The token ledger takes at most 256 bytes of well-formed pjson. The
//! envelope is one pjson value, a byte array, of: `E` `C`, version 1,
//! step, flags, the acting account (8), what is held after the transfer
//! (8), then the user's own data.
//!
//! THE MARKER PROVES NOTHING: anyone writes any data in a transfer of
//! their own. A transfer is a step of a ticket only if the escrow SENT it
//! out of one of its HELD addresses; [`step_of`] is that check.

use crate::{Account, Addr, Amount, KIND_HELD};

pub const VERSION: u8 = 1;
const HEADER: usize = 21;
const CLOSED: u8 = 1;
const DISPUTED: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub step: u8,
    /// This transfer closes the ticket.
    pub closed: bool,
    /// The ticket is disputed after it.
    pub disputed: bool,
    pub by: Account,
    /// What the HELD address holds after this transfer, as the escrow
    /// computed it (what it read before, less the amount).
    pub held: Amount,
    /// The user's own data.
    pub data: Vec<u8>,
}

pub fn pack(e: &Envelope) -> Vec<u8> {
    let mut raw = Vec::with_capacity(HEADER + e.data.len());
    raw.extend_from_slice(b"EC");
    raw.push(VERSION);
    raw.push(e.step);
    raw.push(if e.closed { CLOSED } else { 0 } | if e.disputed { DISPUTED } else { 0 });
    raw.extend_from_slice(&e.by.to_le_bytes());
    raw.extend_from_slice(&e.held.to_le_bytes());
    raw.extend_from_slice(&e.data);
    psio::pjson::to_pjson(&raw)
}

/// The envelope in a transfer's data, by its form alone. NOT a statement
/// that the escrow wrote it: see [`step_of`].
pub fn unpack(data: &[u8]) -> Option<Envelope> {
    let raw: Vec<u8> = psio::pjson::from_pjson(data).ok()?;
    if raw.len() < HEADER || &raw[..2] != b"EC" || raw[2] != VERSION {
        return None;
    }
    Some(Envelope {
        step: raw[3],
        closed: raw[4] & CLOSED != 0,
        disputed: raw[4] & DISPUTED != 0,
        by: u64::from_le_bytes(raw[5..13].try_into().unwrap()),
        held: u64::from_le_bytes(raw[13..21].try_into().unwrap()),
        data: raw[HEADER..].to_vec(),
    })
}

/// The step a transfer of the token ledger records, if it is one: the
/// escrow itself sent it (`by`, the sender the ledger recorded) out of a
/// HELD address of its own. Anything else, whatever its data says, is
/// not a step.
pub fn step_of(escrow: Account, by: Account, from: &Addr, data: &[u8]) -> Option<Envelope> {
    if by != escrow || from.trustee != escrow || from.kind != KIND_HELD || from.tag == 0 {
        return None;
    }
    unpack(data)
}
