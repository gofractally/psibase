//! What `auth-multi` tells people.
//!
//! - That a proposal of an account they are a member of was made,
//!   approved, sent, rejected, withdrawn or has expired. It goes to the
//!   account's members, the proposer and the account, and to nobody
//!   else. It carries the proposal's number, the account and who acted;
//!   the reason and the actions are read from the query service.
//! - That the members of an account changed: who was added, who was
//!   removed and whose level changed. It goes to the members before and
//!   after and to the account. A session acting as the account follows
//!   it and leaves at once when its person is among the removed.
//!
//! Streamed as UI events: the node keeps nothing of them.

use event_wire::bytes::{Reader, Writer};
use event_wire::{Account, Audience, Kind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Proposed {
        id: u64,
        account: Account,
        actor: Account,
    },
    Approved {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// The actions were sent as the account. Sent by the account itself
    /// (its own send, which it is billed for): no actor (0). Sent by a
    /// member, who was billed for the send: the actor is that member.
    Sent {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// `closed`: enough members rejected that it can no longer pass.
    Rejected {
        id: u64,
        account: Account,
        actor: Account,
        closed: bool,
    },
    Withdrawn {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// Swept after its time; no actor (0).
    Expired {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// Who may act as `account` changed.
    MembersChanged {
        account: Account,
        added: Vec<Account>,
        removed: Vec<Account>,
        /// Still members, at another level.
        changed: Vec<Account>,
    },
}

impl Event {
    /// Which of the service's events this is. Part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::Proposed { .. } => 0,
            Event::Approved { .. } => 1,
            Event::Sent { .. } => 2,
            Event::Rejected { .. } => 3,
            Event::Withdrawn { .. } => 4,
            Event::Expired { .. } => 5,
            Event::MembersChanged { .. } => 6,
        }
    }

    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::Proposed { id, account, actor }
            | Event::Approved { id, account, actor }
            | Event::Sent { id, account, actor }
            | Event::Withdrawn { id, account, actor }
            | Event::Expired { id, account, actor } => {
                w.u64(*id).u64(*account).u64(*actor);
            }
            Event::Rejected {
                id,
                account,
                actor,
                closed,
            } => {
                w.u64(*id).u64(*account).u64(*actor).u8(*closed as u8);
            }
            // The account, then three lists, each a count in one byte
            // and that many accounts.
            Event::MembersChanged {
                account,
                added,
                removed,
                changed,
            } => {
                w.u64(*account);
                for list in [added, removed, changed] {
                    w.u8(list.len() as u8);
                    for a in list {
                        w.u64(*a);
                    }
                }
            }
        }
        w.0
    }

    pub fn from_data(index: u8, data: &[u8]) -> Option<Event> {
        let mut r = Reader(data);
        if index == 6 {
            let account = r.u64()?;
            let mut lists: [Vec<Account>; 3] = Default::default();
            for list in &mut lists {
                for _ in 0..r.u8()? {
                    list.push(r.u64()?);
                }
            }
            r.end()?;
            let [added, removed, changed] = lists;
            return Some(Event::MembersChanged {
                account,
                added,
                removed,
                changed,
            });
        }
        let (id, account, actor) = (r.u64()?, r.u64()?, r.u64()?);
        let event = match index {
            0 => Event::Proposed { id, account, actor },
            1 => Event::Approved { id, account, actor },
            2 => Event::Sent { id, account, actor },
            3 => Event::Rejected {
                id,
                account,
                actor,
                closed: match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
            },
            4 => Event::Withdrawn { id, account, actor },
            5 => Event::Expired { id, account, actor },
            _ => return None,
        };
        r.end()?;
        Some(event)
    }
}

/// Emits an event to `readers` (at most `event_wire::MAX_READERS`; more
/// are cut). Inside a transaction only.
pub fn emit(event: &Event, readers: &[Account]) {
    let mut audience = match Audience::of(readers) {
        Audience::Accounts(list) => list,
        Audience::Public => Vec::new(),
    };
    audience.truncate(event_wire::MAX_READERS);
    let packed = event_wire::pack(&Audience::Accounts(audience), event.index(), &event.data());
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = (packed, Kind::Ui);
}
