//! THE ENVELOPE: the escrow's record of a step that moves funds, carried
//! in the `data` of the token ledger's transfer, which is that step's one
//! event (`../DESIGN.md` section 8).
//!
//! The token ledger takes at most 256 bytes of well-formed pjson. The
//! envelope is one pjson value, a byte array, of: `E` `C`, version 1,
//! step, flags, the acting account (8), what is held after the transfer
//! (8), the buyer (8), the agent (8), the expiry (4), then the user's own
//! data.
//!
//! THE MARKER PROVES NOTHING: anyone writes any data in a transfer of
//! their own. A transfer is a step of a ticket only if the escrow SENT it
//! out of one of its HELD addresses; [`step_of`] is that check.

use crate::{Account, Addr, Amount, KIND_HELD, KIND_RELEASED};

pub const VERSION: u8 = 1;
const HEADER: usize = 41;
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
    /// The ticket's buyer, agent and expiry: what a reader needs to say
    /// who may read the step once the ticket's row is gone (the seller
    /// is the beneficiary of the transfer's address).
    pub buyer: Account,
    pub agent: Account,
    pub expires: u32,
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
    raw.extend_from_slice(&e.buyer.to_le_bytes());
    raw.extend_from_slice(&e.agent.to_le_bytes());
    raw.extend_from_slice(&e.expires.to_le_bytes());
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
        buyer: u64::from_le_bytes(raw[21..29].try_into().unwrap()),
        agent: u64::from_le_bytes(raw[29..37].try_into().unwrap()),
        expires: u32::from_le_bytes(raw[37..41].try_into().unwrap()),
        data: raw[HEADER..].to_vec(),
    })
}

/// The step a transfer of the token ledger records, if it is one: THE
/// ESCROW ITSELF SENT IT (`by`, the sender the ledger recorded) and one
/// of its two addresses is the escrow's own, under a ticket's tag. The
/// escrow sends no other transfers. Anything else, whatever its data
/// says, is not a step.
pub fn step_of(
    escrow: Account,
    by: Account,
    from: &Addr,
    to: &Addr,
    data: &[u8],
) -> Option<Envelope> {
    let own = |a: &Addr| {
        a.trustee == escrow && (a.kind == KIND_HELD || a.kind == KIND_RELEASED) && a.tag != 0
    };
    if by != escrow || !(own(from) || own(to)) {
        return None;
    }
    unpack(data)
}
