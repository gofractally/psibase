//! What `auth-multi` tells people: that a proposal of an account they are
//! a member of was made, approved, issued, rejected, withdrawn or has
//! expired. Each goes to the account's members and the proposer and to
//! nobody else. It carries the proposal's number, the account and who
//! acted; the reason and the actions are read from the service
//! (`awaiting`, `proposalsOf`).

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
    /// The actions were issued; `actor` brought the last approval.
    Issued {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// `erased`: enough members rejected that it can no longer pass.
    Rejected {
        id: u64,
        account: Account,
        actor: Account,
        erased: bool,
    },
    Withdrawn {
        id: u64,
        account: Account,
        actor: Account,
    },
    /// Swept after its time; no actor.
    Expired {
        id: u64,
        account: Account,
        actor: Account,
    },
}

impl Event {
    /// Which of the service's events this is. Part of the interface.
    pub fn index(&self) -> u8 {
        match self {
            Event::Proposed { .. } => 0,
            Event::Approved { .. } => 1,
            Event::Issued { .. } => 2,
            Event::Rejected { .. } => 3,
            Event::Withdrawn { .. } => 4,
            Event::Expired { .. } => 5,
        }
    }

    pub fn data(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Event::Proposed { id, account, actor }
            | Event::Approved { id, account, actor }
            | Event::Issued { id, account, actor }
            | Event::Withdrawn { id, account, actor }
            | Event::Expired { id, account, actor } => {
                w.u64(*id).u64(*account).u64(*actor);
            }
            Event::Rejected {
                id,
                account,
                actor,
                erased,
            } => {
                w.u64(*id).u64(*account).u64(*actor).u8(*erased as u8);
            }
        }
        w.0
    }

    pub fn from_data(index: u8, data: &[u8]) -> Option<Event> {
        let mut r = Reader(data);
        let (id, account, actor) = (r.u64()?, r.u64()?, r.u64()?);
        let event = match index {
            0 => Event::Proposed { id, account, actor },
            1 => Event::Approved { id, account, actor },
            2 => Event::Issued { id, account, actor },
            3 => Event::Rejected {
                id,
                account,
                actor,
                erased: match r.u8()? {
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

/// Emits an event to `readers`. Inside a transaction only. Streamed as a
/// UI event: the node keeps nothing of it.
pub fn emit(event: &Event, readers: &[Account]) {
    let packed = event_wire::pack(&Audience::of(readers), event.index(), &event.data());
    #[cfg(target_family = "wasm")]
    unsafe {
        psibase::native_raw::emitEvent(Kind::Ui as u32, packed.as_ptr(), packed.len() as u32)
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = (packed, Kind::Ui);
}
